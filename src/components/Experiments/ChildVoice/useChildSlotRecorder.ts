import { useEffect, useRef, useState } from 'react'

import {
  type ChildSlotAudioArtifacts,
  createChildSlotAudioArtifacts,
  resampleAudio,
} from './audioUtils'

type RecorderPhase = 'idle' | 'listening' | 'captured' | 'error'

interface UseChildSlotRecorderOptions {
  onSpeechCaptured?: (artifacts: ChildSlotAudioArtifacts) => void
}

export function useChildSlotRecorder(options: UseChildSlotRecorderOptions = {}) {
  const [phase, setPhase] = useState<RecorderPhase>('idle')
  const [permissionState, setPermissionState] = useState<
    'unknown' | 'granted' | 'denied'
  >('unknown')
  const [volumeLevel, setVolumeLevel] = useState(0)
  const [lastAudio, setLastAudio] = useState<ChildSlotAudioArtifacts | null>(null)
  const [recorderError, setRecorderError] = useState<string | null>(null)
  const [listening, setListening] = useState(false)
  const [loading, setLoading] = useState(false)

  const streamRef = useRef<MediaStream | null>(null)
  const audioContextRef = useRef<AudioContext | null>(null)
  const sourceRef = useRef<MediaStreamAudioSourceNode | null>(null)
  const processorRef = useRef<ScriptProcessorNode | null>(null)
  const sinkGainRef = useRef<GainNode | null>(null)
  const samplesRef = useRef<Float32Array[]>([])

  useEffect(() => {
    return () => {
      void cleanupAudio()
    }
  }, [])

  async function startListening() {
    if (listening || loading) return

    setLoading(true)
    setRecorderError(null)

    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: {
          channelCount: 1,
          echoCancellation: true,
          noiseSuppression: true,
          autoGainControl: true,
        },
      })

      const audioContext = new AudioContext()
      const source = audioContext.createMediaStreamSource(stream)
      const processor = audioContext.createScriptProcessor(4096, 1, 1)
      const sinkGain = audioContext.createGain()
      sinkGain.gain.value = 0

      samplesRef.current = []
      processor.onaudioprocess = (event) => {
        const input = event.inputBuffer.getChannelData(0)
        const copy = new Float32Array(input.length)
        copy.set(input)
        samplesRef.current.push(copy)
        setVolumeLevel(calculateRms(input))
      }

      source.connect(processor)
      processor.connect(sinkGain)
      sinkGain.connect(audioContext.destination)

      streamRef.current = stream
      audioContextRef.current = audioContext
      sourceRef.current = source
      processorRef.current = processor
      sinkGainRef.current = sinkGain

      setPermissionState('granted')
      setPhase('listening')
      setListening(true)
    } catch (error) {
      const nextMessage =
        error instanceof Error ? error.message : '无法打开麦克风'

      if (
        nextMessage.toLowerCase().includes('denied') ||
        nextMessage.includes('Permission')
      ) {
        setPermissionState('denied')
      }

      setRecorderError(nextMessage)
      setPhase('error')
    } finally {
      setLoading(false)
    }
  }

  async function pauseListening(nextPhase: RecorderPhase = 'idle') {
    if (!listening) {
      setPhase(nextPhase)
      return
    }

    const sampleRate = audioContextRef.current?.sampleRate ?? 48_000
    const merged = mergeSamples(samplesRef.current)
    await cleanupAudio()

    if (!merged.length) {
      setRecorderError('这次没有录到声音，请再试一次。')
      setPhase('error')
      return
    }

    const normalized = resampleAudio(merged, sampleRate, 16_000)
    const artifacts = createChildSlotAudioArtifacts(normalized, 16_000)

    setLastAudio(artifacts)
    setPhase('captured')
    options.onSpeechCaptured?.(artifacts)

    if (nextPhase === 'idle') {
      setPhase('idle')
    }
  }

  function resetRecording() {
    setLastAudio(null)
    setRecorderError(null)
    setVolumeLevel(0)
    setPhase('idle')
  }

  async function cleanupAudio() {
    setListening(false)
    setVolumeLevel(0)

    const processor = processorRef.current
    if (processor) {
      processor.disconnect()
      processor.onaudioprocess = null
      processorRef.current = null
    }

    if (sourceRef.current) {
      sourceRef.current.disconnect()
      sourceRef.current = null
    }

    if (sinkGainRef.current) {
      sinkGainRef.current.disconnect()
      sinkGainRef.current = null
    }

    if (audioContextRef.current) {
      await audioContextRef.current.close().catch(() => undefined)
      audioContextRef.current = null
    }

    if (streamRef.current) {
      for (const track of streamRef.current.getTracks()) {
        track.stop()
      }
      streamRef.current = null
    }
  }

  return {
    phase,
    permissionState,
    volumeLevel,
    lastAudio,
    recorderError,
    listening,
    userSpeaking: listening && volumeLevel > 0.05,
    loading,
    startListening,
    pauseListening,
    resetRecording,
  }
}

function mergeSamples(chunks: Float32Array[]): Float32Array {
  const totalLength = chunks.reduce((sum, chunk) => sum + chunk.length, 0)
  const merged = new Float32Array(totalLength)
  let offset = 0

  for (const chunk of chunks) {
    merged.set(chunk, offset)
    offset += chunk.length
  }

  return merged
}

function calculateRms(samples: Float32Array): number {
  let sum = 0
  for (const sample of samples) {
    sum += sample * sample
  }

  const rms = Math.sqrt(sum / Math.max(samples.length, 1))
  return Math.min(1, rms * 3.2)
}
