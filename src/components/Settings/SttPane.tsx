import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useAppStore } from '../../stores/appStore'
import { useAuthStore } from '../../stores/authStore'
import { STT_PROVIDERS, LANGUAGES } from '../../lib/constants'
import {
  benchSttConnection,
  listAudioInputDevices,
  measureAudioInputHealth,
  recoverSttApiKey,
  testSttConnection,
  type AudioInputHealthReport,
} from '../../lib/tauri'
import { FormField } from './shared/FormField'
import { CheckCircle2, XCircle, Loader2, Crown } from 'lucide-react'

export function SttPane() {
  const config = useAppStore((s) => s.config)
  const updateConfig = useAppStore((s) => s.updateConfig)
  const sttTestStatus = useAppStore((s) => s.sttTestStatus)
  const setSttTestStatus = useAppStore((s) => s.setSttTestStatus)
  const sttLatencyMs = useAppStore((s) => s.sttLatencyMs)
  const setSttLatencyMs = useAppStore((s) => s.setSttLatencyMs)
  const { user, plan } = useAuthStore()
  const { t } = useTranslation()
  const [audioDevices, setAudioDevices] = useState<string[]>([])
  const [audioHealth, setAudioHealth] = useState<AudioInputHealthReport | null>(null)
  const [audioHealthStatus, setAudioHealthStatus] = useState<'idle' | 'testing' | 'error'>('idle')
  const [sttErrorDetail, setSttErrorDetail] = useState<string | null>(null)

  const isCloud = config.stt_provider === 'cloud'
  const isLocal = config.stt_provider === 'local-whisper'
  const isVolcengineStt = config.stt_provider.startsWith('volcengine-')
  const hasPlaceholderKey =
    !config.stt_api_key.trim() || config.stt_api_key.trim() === 'local-whisper'

  const recoverKeyIfNeeded = async (provider: typeof config.stt_provider) => {
    if (provider === 'local-whisper' || provider === 'cloud') return null
    if (!hasPlaceholderKey) return config.stt_api_key
    const recovered = await recoverSttApiKey(provider)
    if (recovered) {
      updateConfig({ stt_api_key: recovered })
    }
    return recovered
  }

  useEffect(() => {
    let cancelled = false
    listAudioInputDevices()
      .then((devices) => {
        if (!cancelled && Array.isArray(devices)) {
          setAudioDevices(devices)
        }
      })
      .catch(() => {
        if (!cancelled) {
          setAudioDevices([])
        }
      })
    return () => {
      cancelled = true
    }
  }, [])

  const handleTest = async () => {
    setSttTestStatus('testing')
    setSttLatencyMs(null)
    setSttErrorDetail(null)
    try {
      const recoveredKey = await recoverKeyIfNeeded(config.stt_provider)
      const apiKey = recoveredKey ?? config.stt_api_key
      const ok = await testSttConnection(apiKey, config.stt_provider)
      if (!ok) {
        setSttTestStatus('error')
        setSttErrorDetail(isVolcengineStt ? t('settings.volcengineCredentialHelp') : null)
        return
      }

      try {
        const ms = await benchSttConnection(apiKey, config.stt_provider)
        console.log('[STT Test] Received latency:', ms, 'type:', typeof ms)
        setSttLatencyMs(ms)
      } catch (benchErr) {
        console.warn('[STT Benchmark] Falling back to success without latency:', benchErr)
      }

      setSttTestStatus('success')
    } catch (err) {
      console.error('[STT Test] Error:', err)
      setSttTestStatus('error')
      const detail = err instanceof Error ? err.message : String(err)
      setSttErrorDetail(
        isVolcengineStt ? formatVolcengineErrorDetail(detail, t) : detail,
      )
    }
  }

  const handleAudioHealthCheck = async () => {
    setAudioHealthStatus('testing')
    setAudioHealth(null)
    try {
      const report = await measureAudioInputHealth(config.audio_input_device || null, 5000)
      setAudioHealth(report)
      setAudioHealthStatus('idle')
    } catch (err) {
      console.error('[Audio Health] Error:', err)
      setAudioHealthStatus('error')
    }
  }

  const healthTone =
    audioHealth?.verdict === 'ready'
      ? 'text-success'
      : audioHealth?.verdict === 'low'
        ? 'text-amber-500'
        : 'text-error'

  return (
    <div className="space-y-5">
      <FormField label={t('settings.provider')}>
        <select
          value={config.stt_provider}
          onChange={async (e) => {
            const provider = e.target.value as typeof config.stt_provider
            updateConfig({ stt_provider: provider })
            if (provider !== 'local-whisper' && provider !== 'cloud' && hasPlaceholderKey) {
              const recovered = await recoverSttApiKey(provider)
              if (recovered) {
                updateConfig({ stt_api_key: recovered })
              }
            }
            setSttTestStatus('idle')
            setSttLatencyMs(null)
            setSttErrorDetail(null)
          }}
          className="jelly-btn w-full px-3 py-2.5 bg-bg-secondary border border-border rounded-[10px] text-[13px] text-text-primary outline-none focus:border-border-focus transition-colors"
        >
          {STT_PROVIDERS.map((p) => (
            <option key={p.value} value={p.value}>
              {p.label}
            </option>
          ))}
        </select>
      </FormField>

      <FormField label="麦克风输入设备">
        <select
          value={config.audio_input_device ?? ''}
          onChange={(e) => updateConfig({ audio_input_device: e.target.value })}
          className="jelly-btn w-full px-3 py-2.5 bg-bg-secondary border border-border rounded-[10px] text-[13px] text-text-primary outline-none focus:border-border-focus transition-colors"
        >
          <option value="">系统默认麦克风</option>
          {audioDevices.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </select>
        <p className="text-[11px] text-text-tertiary mt-1.5">
          如果 API 测试成功但实际录音提示没有语音，通常是这里选到了静音或错误的麦克风。
        </p>
        <div className="mt-3 jelly-card ui-bubble-card-subtle border border-border rounded-[12px] p-3 space-y-2">
          <div className="flex items-center justify-between gap-3">
            <div>
              <div className="text-[12px] font-medium text-text-primary">麦克风健康检查</div>
              <p className="text-[11px] text-text-tertiary">
                直接读取系统麦克风 5 秒，判断输入音量是否足够 STT 识别。
              </p>
            </div>
            <button
              onClick={handleAudioHealthCheck}
              disabled={audioHealthStatus === 'testing'}
              className="jelly-btn px-3 py-2 bg-bg-tertiary text-text-primary rounded-[10px] text-[12px] border border-border cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed inline-flex items-center gap-1.5"
            >
              {audioHealthStatus === 'testing' && <Loader2 size={13} className="animate-spin" />}
              {audioHealthStatus === 'testing' ? '请说话 5 秒' : '开始检测'}
            </button>
          </div>
          {audioHealth && (
            <div className="space-y-1 text-[11px] text-text-secondary">
              <p className={healthTone}>{audioHealth.message}</p>
              <p>
                RMS {audioHealth.rms_db.toFixed(1)} dB / Peak {audioHealth.peak_db.toFixed(1)} dB /
                非静音 {(audioHealth.non_silent_ratio * 100).toFixed(1)}%
              </p>
              <p>
                设备：{audioHealth.device_name} · {audioHealth.sample_rate}Hz ·{' '}
                {audioHealth.channels}
                声道
              </p>
            </div>
          )}
          {audioHealthStatus === 'error' && (
            <p className="text-[11px] text-error">麦克风检测失败，请确认设备没有被其他程序独占。</p>
          )}
        </div>
      </FormField>

      {isCloud ? (
        <div className="jelly-card ui-bubble-card border border-border rounded-[10px] px-3 py-3 space-y-2">
          <div className="flex items-center gap-2 text-[13px]">
            <Crown size={14} className="text-accent" />
            <span className="text-text-primary font-medium">{t('settings.cloudSttPro')}</span>
          </div>
          {!user ? (
            <p className="text-[12px] text-text-secondary">{t('settings.sttSignInHint')}</p>
          ) : plan !== 'pro' ? (
            <p className="text-[12px] text-text-secondary">{t('settings.sttUpgradeHint')}</p>
          ) : (
            <p className="text-[12px] text-green-500">{t('settings.sttProActive')}</p>
          )}
        </div>
      ) : isLocal ? (
        <div className="jelly-card ui-bubble-card border border-border rounded-[10px] px-3 py-3 space-y-2">
          <div className="text-[13px] font-medium text-text-primary">Local Whisper</div>
          <p className="text-[12px] text-text-secondary">
            本地语音识别服务已经内置，不需要再填写 STT API Key。中文输出会统一为简体中文。
          </p>
          <button
            onClick={handleTest}
            disabled={sttTestStatus === 'testing'}
            className="jelly-btn-accent px-4 py-2.5 bg-accent text-white rounded-[10px] text-[13px] border-none cursor-pointer hover:bg-accent-hover disabled:opacity-40 disabled:cursor-not-allowed transition-colors inline-flex items-center gap-1.5"
          >
            {sttTestStatus === 'testing' && <Loader2 size={14} className="animate-spin" />}
            {t('settings.test')}
          </button>
          {sttTestStatus === 'success' && (
            <p className="flex items-center gap-1 text-[12px] text-success">
              <CheckCircle2 size={13} />{' '}
              {sttLatencyMs !== null ? `${sttLatencyMs}ms` : t('settings.connectionSuccess')}
            </p>
          )}
          {(sttTestStatus === 'error' || sttErrorDetail) && (
            <div className="space-y-1">
              <p className="flex items-center gap-1 text-[12px] text-error">
                <XCircle size={13} /> {t('settings.connectionFailedConfig')}
              </p>
              {sttErrorDetail && <p className="text-[11px] text-error">{sttErrorDetail}</p>}
            </div>
          )}
        </div>
      ) : (
        <FormField label={t('settings.apiKey')}>
          <div className="flex gap-2">
            <input
              type="password"
              value={config.stt_api_key}
              onChange={(e) => {
                updateConfig({ stt_api_key: e.target.value })
                setSttTestStatus('idle')
                setSttLatencyMs(null)
                setSttErrorDetail(null)
              }}
              placeholder={t('settings.enterApiKey')}
              className="jelly-btn flex-1 px-3 py-2.5 bg-bg-secondary border border-border rounded-[10px] text-[13px] text-text-primary outline-none focus:border-border-focus transition-colors"
            />
            <button
              onClick={handleTest}
              disabled={sttTestStatus === 'testing'}
              className="jelly-btn-accent px-4 py-2.5 bg-accent text-white rounded-[10px] text-[13px] border-none cursor-pointer hover:bg-accent-hover disabled:opacity-40 disabled:cursor-not-allowed transition-colors flex items-center gap-1.5"
            >
              {sttTestStatus === 'testing' && <Loader2 size={14} className="animate-spin" />}
              {t('settings.test')}
            </button>
          </div>
          {sttTestStatus === 'success' && (
            <p className="flex items-center gap-1 text-[12px] text-success mt-2">
              <CheckCircle2 size={13} />{' '}
              {sttLatencyMs !== null ? `${sttLatencyMs}ms` : t('settings.connectionSuccess')}
            </p>
          )}
          {(sttTestStatus === 'error' || sttErrorDetail) && (
            <div className="space-y-1 mt-2">
              <p className="flex items-center gap-1 text-[12px] text-error">
                <XCircle size={13} /> {t('settings.connectionFailedConfig')}
              </p>
              {sttErrorDetail && <p className="text-[11px] text-error">{sttErrorDetail}</p>}
            </div>
          )}
          {isVolcengineStt && (
            <p className="text-[11px] text-text-tertiary mt-1.5">
              {t('settings.volcengineCredentialHint')}
            </p>
          )}
          <p className="text-[11px] text-text-tertiary mt-1.5">{t('settings.storedLocally')}</p>
        </FormField>
      )}

      <FormField label={t('settings.sttLanguage')}>
        <select
          value={config.stt_language}
          onChange={(e) => updateConfig({ stt_language: e.target.value })}
          className="jelly-btn w-full px-3 py-2.5 bg-bg-secondary border border-border rounded-[10px] text-[13px] text-text-primary outline-none focus:border-border-focus transition-colors"
        >
          {LANGUAGES.map((l) => (
            <option key={l.value} value={l.value}>
              {l.label}
            </option>
          ))}
        </select>
      </FormField>
    </div>
  )
}

function formatVolcengineErrorDetail(detail: string, t: (key: string) => string) {
  const normalized = detail.toLowerCase()
  const isNetworkError =
    normalized.includes('error sending request') ||
    normalized.includes('timed out') ||
    normalized.includes('timeout') ||
    normalized.includes('dns') ||
    normalized.includes('connection') ||
    normalized.includes('network') ||
    normalized.includes('certificate') ||
    normalized.includes('tls')

  const message = isNetworkError
    ? t('settings.volcengineNetworkHelp')
    : t('settings.volcengineCredentialHelp')

  return detail ? `${message} (${detail})` : message
}
