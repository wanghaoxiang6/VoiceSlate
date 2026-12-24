use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CaptureState {
    Idle,
    Recording,
}

#[derive(Debug, Clone)]
pub struct AudioConfig {
    pub sample_rate: u32,
    pub channels: u16,
    pub chunk_duration_ms: u32,
    pub input_device_name: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AudioInputHealthReport {
    pub device_name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_ms: u64,
    pub sample_count: usize,
    pub peak: f32,
    pub rms: f32,
    pub peak_db: f32,
    pub rms_db: f32,
    pub non_silent_ratio: f32,
    pub verdict: String,
    pub message: String,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            sample_rate: 16000,
            channels: 1,
            chunk_duration_ms: 20,
            input_device_name: None,
        }
    }
}

/// Maximum audio buffer size in samples before we stop accumulating.
/// ~24 MB of i16 samples ≈ 12.5 min at 16kHz mono, matching the STT provider limits.
const MAX_BUFFER_SAMPLES: usize = 12 * 1024 * 1024;
/// Very low signals are likely device noise, not speech. Avoid amplifying them.
const AGC_NOISE_FLOOR_RMS: f32 = 0.001;
/// Target RMS for speech sent to cloud STT. This keeps quiet USB microphones usable.
const AGC_TARGET_RMS: f32 = 0.06;
/// Clamp automatic gain so noisy rooms do not get amplified without bound.
const AGC_MAX_GAIN: f32 = 12.0;

/// Handle to control audio capture running on a dedicated thread.
/// This is Send + Sync safe because it only holds channels and atomic state.
pub struct AudioCaptureHandle {
    stop_tx: Option<std::sync::mpsc::Sender<()>>,
    volume: Arc<Mutex<f32>>,
    state: Arc<Mutex<CaptureState>>,
}

impl AudioCaptureHandle {
    /// Start audio capture on a dedicated thread. Returns a handle and a receiver for audio chunks.
    pub fn start(config: AudioConfig) -> Result<(Self, mpsc::Receiver<Vec<u8>>)> {
        let (audio_tx, audio_rx) = mpsc::channel::<Vec<u8>>(200);
        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
        let volume = Arc::new(Mutex::new(0.0f32));
        let state = Arc::new(Mutex::new(CaptureState::Recording));

        let vol_clone = volume.clone();
        let state_clone = state.clone();

        // Audio capture must run on a dedicated OS thread because cpal::Stream is !Send
        std::thread::spawn(move || {
            if let Err(e) = run_capture(config, audio_tx, stop_rx, vol_clone, state_clone) {
                tracing::error!("Audio capture thread error: {}", e);
            }
        });

        Ok((
            Self {
                stop_tx: Some(stop_tx),
                volume,
                state,
            },
            audio_rx,
        ))
    }

    pub fn stop(&mut self) {
        // Signal the capture thread to stop
        self.stop_tx = None;
        *self.volume.lock().unwrap_or_else(|e| e.into_inner()) = 0.0;
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = CaptureState::Idle;
    }

    pub fn get_volume(&self) -> f32 {
        *self.volume.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn state(&self) -> CaptureState {
        *self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

// 跨回调保留滤波历史和采样位置，避免高频混入语音以及分段取整丢样。
struct VoiceResampler {
    input: u64,
    output: u64,
    phase: u64,
    taps: [f32; 63],
    past: [f32; 64],
    head: usize,
}

impl VoiceResampler {
    fn new(from: u32, to: u32) -> Self {
        let mut taps = [0.0f32; 63];
        if from > to {
            // 加汉明窗的低通滤波器。设备为 48 千赫时，截止频率为 7.2 千赫。
            let cutoff = 0.45 * to as f64 / from as f64;
            let pi = std::f64::consts::PI;
            for (i, tap) in taps.iter_mut().enumerate() {
                let x = i as f64 - 31.0;
                let value = if i == 31 {
                    2.0 * cutoff
                } else {
                    (2.0 * pi * cutoff * x).sin() / (pi * x)
                };
                *tap = (value * (0.54 - 0.46 * (2.0 * pi * i as f64 / 62.0).cos())) as f32;
            }
            let sum: f32 = taps.iter().sum();
            for tap in &mut taps {
                *tap /= sum;
            }
        } else {
            taps[0] = 1.0;
        }
        Self {
            input: from.max(1) as u64,
            output: to.max(1) as u64,
            phase: 0,
            taps,
            past: [0.0; 64],
            head: 0,
        }
    }

    fn process(&mut self, samples: &[f32]) -> Vec<f32> {
        if self.input == self.output {
            return samples.to_vec();
        }
        let mut out =
            Vec::with_capacity((samples.len() as u64 * self.output / self.input) as usize + 1);
        for &sample in samples {
            self.head = (self.head + 63) & 63;
            self.past[self.head] = sample;
            self.phase += self.output;
            while self.phase >= self.input {
                self.phase -= self.input;
                let frac = self.phase as f32 / self.output as f32;
                let mut value = 0.0;
                for (i, &tap) in self.taps.iter().enumerate() {
                    let idx = (self.head + i) & 63;
                    let now = self.past[idx];
                    value += tap * (now + frac * (self.past[(idx + 1) & 63] - now));
                }
                out.push(value);
            }
        }
        out
    }
}

// 只有成功发送才从缓存移除。队列暂满时留到下一次回调。
fn forward_ready(buf: &mut Vec<i16>, size: usize, sender: &mpsc::Sender<Vec<u8>>) {
    while buf.len() >= size {
        let Ok(slot) = sender.try_reserve() else {
            break;
        };
        let bytes = buf.drain(..size).flat_map(i16::to_le_bytes).collect();
        slot.send(bytes);
    }
}

/// Mix multi-channel audio down to mono by choosing the strongest sample in
/// each frame. Some USB microphones expose two channels where one channel is
/// phase-inverted or mostly silent; averaging those channels can cancel the
/// voice into near-silence even while the Windows volume meter looks healthy.
fn to_mono(samples: &[f32], channels: u16) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }
    let ch = channels as usize;
    samples
        .chunks(ch)
        .map(|frame| {
            frame
                .iter()
                .copied()
                .max_by(|a, b| {
                    a.abs()
                        .partial_cmp(&b.abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .unwrap_or(0.0)
        })
        .collect()
}

fn apply_automatic_gain(samples: &mut [f32]) -> f32 {
    if samples.is_empty() {
        return 1.0;
    }

    let rms =
        (samples.iter().map(|sample| sample * sample).sum::<f32>() / samples.len() as f32).sqrt();
    if rms < AGC_NOISE_FLOOR_RMS {
        return 1.0;
    }

    let gain = (AGC_TARGET_RMS / rms).clamp(1.0, AGC_MAX_GAIN);
    if gain <= 1.0 {
        return 1.0;
    }

    for sample in samples {
        *sample = (*sample * gain).clamp(-1.0, 1.0);
    }

    gain
}

fn samples_to_f32<T>(data: &[T]) -> Vec<f32>
where
    T: Sample,
    f32: FromSample<T>,
{
    data.iter()
        .copied()
        .map(f32::from_sample)
        .collect::<Vec<f32>>()
}

fn build_health_input_stream<T>(
    device: &cpal::Device,
    stream_config: &cpal::StreamConfig,
    channels: u16,
    samples_ref: Arc<Mutex<Vec<f32>>>,
    max_samples: usize,
) -> Result<cpal::Stream>
where
    T: Sample + SizedSample,
    f32: FromSample<T>,
{
    Ok(device.build_input_stream(
        stream_config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            let data = samples_to_f32(data);
            let mono = if channels > 1 {
                to_mono(&data, channels)
            } else {
                data
            };
            if let Ok(mut target) = samples_ref.lock() {
                let remaining = max_samples.saturating_sub(target.len());
                if remaining > 0 {
                    target.extend(mono.into_iter().take(remaining));
                }
            }
        },
        |err| {
            tracing::error!("Audio health check capture error: {}", err);
        },
        None,
    )?)
}

#[allow(clippy::too_many_arguments)]
fn build_capture_input_stream<T>(
    device: &cpal::Device,
    stream_config: &cpal::StreamConfig,
    sender: mpsc::Sender<Vec<u8>>,
    volume: Arc<Mutex<f32>>,
    buffer: Arc<Mutex<Vec<i16>>>,
    device_sample_rate: u32,
    device_channels: u16,
    target_rate: u32,
    target_channels: u16,
    samples_per_chunk: usize,
) -> Result<cpal::Stream>
where
    T: Sample + SizedSample,
    f32: FromSample<T>,
{
    let mut converter = VoiceResampler::new(device_sample_rate, target_rate);
    Ok(device.build_input_stream(
        stream_config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            if data.is_empty() {
                return;
            }
            let data = samples_to_f32(data);
            let rms = (data.iter().map(|s| s * s).sum::<f32>() / data.len() as f32).sqrt();
            if let Ok(mut v) = volume.lock() {
                *v = rms.min(1.0);
            }

            let mono = if device_channels > target_channels {
                to_mono(&data, device_channels)
            } else {
                data
            };

            let mut resampled = if device_sample_rate != target_rate {
                converter.process(&mono)
            } else {
                mono
            };
            let gain = apply_automatic_gain(&mut resampled);
            if gain > 1.0 {
                tracing::trace!("Applied audio automatic gain: {:.2}x", gain);
            }

            let mut buf = buffer.lock().unwrap_or_else(|e| e.into_inner());
            for &sample in &resampled {
                if buf.len() >= MAX_BUFFER_SAMPLES {
                    break;
                }
                let s = (sample * 32767.0).clamp(-32768.0, 32767.0) as i16;
                buf.push(s);
            }

            forward_ready(&mut buf, samples_per_chunk, &sender);
        },
        |err| {
            tracing::error!("Audio capture error: {}", err);
        },
        None,
    )?)
}

pub fn measure_input_health(
    input_device_name: Option<String>,
    duration_ms: u64,
) -> Result<AudioInputHealthReport> {
    let duration_ms = duration_ms.clamp(1_000, 8_000);
    let host = cpal::default_host();
    let preferred_device_name = input_device_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let device = select_input_device(&host, preferred_device_name)?;
    let device_name = device.name().unwrap_or_else(|_| "<unknown>".to_string());
    let default_config = device.default_input_config()?;
    let sample_rate = default_config.sample_rate().0;
    let channels = default_config.channels();
    let sample_format = default_config.sample_format();
    let stream_config = cpal::StreamConfig {
        channels,
        sample_rate: cpal::SampleRate(sample_rate),
        buffer_size: cpal::BufferSize::Default,
    };
    let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
    let samples_ref = samples.clone();
    let max_samples = ((sample_rate as u64 * duration_ms) / 1000) as usize + sample_rate as usize;

    let stream = match sample_format {
        SampleFormat::F32 => build_health_input_stream::<f32>(
            &device,
            &stream_config,
            channels,
            samples_ref,
            max_samples,
        )?,
        SampleFormat::I16 => build_health_input_stream::<i16>(
            &device,
            &stream_config,
            channels,
            samples_ref,
            max_samples,
        )?,
        SampleFormat::U16 => build_health_input_stream::<u16>(
            &device,
            &stream_config,
            channels,
            samples_ref,
            max_samples,
        )?,
        other => anyhow::bail!("Unsupported input sample format: {other}"),
    };

    stream.play()?;
    std::thread::sleep(Duration::from_millis(duration_ms));
    drop(stream);

    let samples = samples.lock().unwrap_or_else(|e| e.into_inner());
    Ok(build_health_report(
        &device_name,
        sample_rate,
        channels,
        duration_ms,
        &samples,
    ))
}

fn build_health_report(
    device_name: &str,
    sample_rate: u32,
    channels: u16,
    duration_ms: u64,
    samples: &[f32],
) -> AudioInputHealthReport {
    let sample_count = samples.len();
    let mut peak = 0.0f32;
    let mut sum_squares = 0.0f64;
    let mut non_silent = 0usize;

    for sample in samples {
        let abs = sample.abs();
        peak = peak.max(abs);
        sum_squares += (*sample as f64) * (*sample as f64);
        if abs >= 0.01 {
            non_silent += 1;
        }
    }

    let rms = if sample_count == 0 {
        0.0
    } else {
        (sum_squares / sample_count as f64).sqrt() as f32
    };
    let peak_db = amplitude_to_db(peak);
    let rms_db = amplitude_to_db(rms);
    let non_silent_ratio = if sample_count == 0 {
        0.0
    } else {
        non_silent as f32 / sample_count as f32
    };
    let verdict = if rms >= 0.02 && peak >= 0.08 && non_silent_ratio >= 0.05 {
        "ready"
    } else if rms >= 0.008 || peak >= 0.03 || non_silent_ratio >= 0.05 {
        "low"
    } else {
        "too_low"
    }
    .to_string();
    let message = match verdict.as_str() {
        "ready" => "麦克风音量足够，应该可以进行云端识别。",
        "low" => "麦克风有声音但偏小，建议调高系统/硬件输入增益；VoiceSlate 会尝试自动增益兜底。",
        _ => "系统录到的声音过低，语音识别通常会判定为没听清。请检查硬件增益、USB 口、驱动或 Windows 输入增强设置。",
    }
    .to_string();

    AudioInputHealthReport {
        device_name: device_name.to_string(),
        sample_rate,
        channels,
        duration_ms,
        sample_count,
        peak,
        rms,
        peak_db,
        rms_db,
        non_silent_ratio,
        verdict,
        message,
    }
}

fn amplitude_to_db(amplitude: f32) -> f32 {
    20.0 * amplitude.max(0.000_001).log10()
}

fn run_capture(
    config: AudioConfig,
    sender: mpsc::Sender<Vec<u8>>,
    stop_rx: std::sync::mpsc::Receiver<()>,
    volume: Arc<Mutex<f32>>,
    state: Arc<Mutex<CaptureState>>,
) -> Result<()> {
    let host = cpal::default_host();
    let preferred_device_name = config
        .input_device_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let device = select_input_device(&host, preferred_device_name)?;

    tracing::info!("Using input device: {:?}", device.name());

    // Use the device's default config instead of forcing 16kHz mono
    let default_config = device.default_input_config()?;
    let device_sample_rate = default_config.sample_rate().0;
    let device_channels = default_config.channels();
    let sample_format = default_config.sample_format();

    tracing::info!(
        "Device default config: {}Hz, {} channels, format: {:?}",
        device_sample_rate,
        device_channels,
        default_config.sample_format()
    );

    let stream_config = cpal::StreamConfig {
        channels: device_channels,
        sample_rate: cpal::SampleRate(device_sample_rate),
        buffer_size: cpal::BufferSize::Default,
    };

    let target_rate = config.sample_rate;
    let target_channels = config.channels;
    let samples_per_chunk = ((target_rate * config.chunk_duration_ms / 1000) as usize).max(1);
    let buffer: Arc<Mutex<Vec<i16>>> = Arc::new(Mutex::new(Vec::with_capacity(samples_per_chunk)));

    let stream = match sample_format {
        SampleFormat::F32 => build_capture_input_stream::<f32>(
            &device,
            &stream_config,
            sender.clone(),
            volume.clone(),
            buffer.clone(),
            device_sample_rate,
            device_channels,
            target_rate,
            target_channels,
            samples_per_chunk,
        )?,
        SampleFormat::I16 => build_capture_input_stream::<i16>(
            &device,
            &stream_config,
            sender.clone(),
            volume.clone(),
            buffer.clone(),
            device_sample_rate,
            device_channels,
            target_rate,
            target_channels,
            samples_per_chunk,
        )?,
        SampleFormat::U16 => build_capture_input_stream::<u16>(
            &device,
            &stream_config,
            sender.clone(),
            volume,
            buffer.clone(),
            device_sample_rate,
            device_channels,
            target_rate,
            target_channels,
            samples_per_chunk,
        )?,
        other => anyhow::bail!("Unsupported input sample format: {other}"),
    };

    stream.play()?;
    *state.lock().unwrap_or_else(|e| e.into_inner()) = CaptureState::Recording;
    tracing::info!(
        "Audio capture started (device: {}Hz {}ch -> target: {}Hz {}ch)",
        device_sample_rate,
        device_channels,
        target_rate,
        target_channels
    );

    // Block until stop signal (sender dropped)
    let _ = stop_rx.recv();

    // Stream is dropped here, stopping capture
    drop(stream);
    // 在专用采集线程送完不足一整包的尾音，不阻塞设备回调。
    let tail = std::mem::take(&mut *buffer.lock().unwrap_or_else(|e| e.into_inner()));
    for part in tail.chunks(samples_per_chunk) {
        let bytes = part.iter().flat_map(|v| v.to_le_bytes()).collect();
        if sender.blocking_send(bytes).is_err() {
            break;
        }
    }
    *state.lock().unwrap_or_else(|e| e.into_inner()) = CaptureState::Idle;
    tracing::info!("Audio capture stopped");
    Ok(())
}

fn select_input_device(host: &cpal::Host, preferred_name: Option<&str>) -> Result<cpal::Device> {
    if let Some(preferred_name) = preferred_name {
        match host.input_devices() {
            Ok(devices) => {
                let mut available_names = Vec::new();
                for device in devices {
                    let name = device.name().unwrap_or_else(|_| "<unknown>".to_string());
                    available_names.push(name.clone());
                    if name == preferred_name {
                        tracing::info!("Using configured input device: {}", preferred_name);
                        return Ok(device);
                    }
                }
                tracing::warn!(
                    "Configured input device not found: {}. Available input devices: {:?}",
                    preferred_name,
                    available_names
                );
            }
            Err(error) => {
                tracing::warn!("Failed to enumerate input devices: {}", error);
            }
        }
    }

    host.default_input_device()
        .ok_or_else(|| anyhow::anyhow!("No input device available"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_mono_keeps_voice_when_stereo_channels_are_phase_inverted() {
        let stereo = vec![0.6, -0.6, -0.4, 0.4, 0.2, -0.2];
        let mono = to_mono(&stereo, 2);

        assert_eq!(mono.len(), 3);
        assert!(mono.iter().all(|sample| sample.abs() > 0.19));
    }

    #[test]
    fn to_mono_uses_loud_channel_when_one_channel_is_quiet() {
        let stereo = vec![0.0, 0.7, 0.1, -0.8];
        let mono = to_mono(&stereo, 2);

        assert_eq!(mono, vec![0.7, -0.8]);
    }

    #[test]
    fn automatic_gain_boosts_quiet_speech() {
        let mut samples = vec![0.006; 320];
        let gain = apply_automatic_gain(&mut samples);

        assert!(gain > 5.0);
        assert!(samples.iter().all(|sample| *sample > 0.03));
    }

    #[test]
    fn automatic_gain_does_not_boost_noise_floor() {
        let mut samples = vec![0.0004; 320];
        let gain = apply_automatic_gain(&mut samples);

        assert_eq!(gain, 1.0);
        assert!(samples
            .iter()
            .all(|sample| (*sample - 0.0004).abs() < f32::EPSILON));
    }

    #[test]
    fn samples_to_f32_converts_i16_audio() {
        let samples = samples_to_f32(&[i16::MIN, 0, i16::MAX]);

        assert!(samples[0] <= -0.99);
        assert_eq!(samples[1], 0.0);
        assert!(samples[2] >= 0.99);
    }

    #[test]
    fn samples_to_f32_centers_u16_audio() {
        let samples = samples_to_f32(&[u16::MIN, 32768, u16::MAX]);

        assert!(samples[0] <= -0.99);
        assert!(samples[1].abs() < 0.001);
        assert!(samples[2] >= 0.99);
    }

    #[test]
    fn health_report_marks_quiet_input_as_too_low() {
        let report = build_health_report("test", 48_000, 2, 5_000, &vec![0.002; 4800]);

        assert_eq!(report.verdict, "too_low");
        assert!(report.rms_db < -50.0);
    }

    #[test]
    fn health_report_marks_speech_level_input_as_ready() {
        let report = build_health_report("test", 48_000, 2, 5_000, &vec![0.08; 4800]);

        assert_eq!(report.verdict, "ready");
        assert!(report.rms_db > -25.0);
    }
}
