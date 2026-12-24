import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useAppStore } from '../../stores/appStore'
import { useAuthStore } from '../../stores/authStore'
import { STT_PROVIDERS, LANGUAGES } from '../../lib/constants'
import {
  benchSttConnection,
  getSttCorrectionSuggestions,
  markSttCorrectionSuggestion,
  updateConfig as saveAppConfig,
  type SttCorrectionSuggestion,
  listAudioInputDevices,
  measureAudioInputHealth,
  recoverSttApiKey,
  testSttConnection,
  type AudioInputHealthReport,
} from '../../lib/tauri'
import { Toggle } from './shared/Toggle'
import { toast } from '../Toast'
import { FormField } from './shared/FormField'
import { CheckCircle2, XCircle, Loader2, Crown, Plus, Ban } from 'lucide-react'

export function SttPane() {
  const config = useAppStore((s) => s.config)
  const updateConfig = useAppStore((s) => s.updateConfig)
  const sttTestStatus = useAppStore((s) => s.sttTestStatus)
  const setSttTestStatus = useAppStore((s) => s.setSttTestStatus)
  const sttLatencyMs = useAppStore((s) => s.sttLatencyMs)
  const setSttLatencyMs = useAppStore((s) => s.setSttLatencyMs)
  const { user, plan } = useAuthStore()
  const { t } = useTranslation()
  const setSavedConfig = useAppStore((s) => s.setSavedConfig)
  const [suggestions, setSuggestions] = useState<SttCorrectionSuggestion[]>([])
  const [suggestionsLoading, setSuggestionsLoading] = useState(false)

  const loadSuggestions = async () => {
    setSuggestionsLoading(true)
    try {
      setSuggestions((await getSttCorrectionSuggestions(1, 12)) ?? [])
    } catch (err) {
      console.error('Failed to load STT correction suggestions:', err)
    } finally {
      setSuggestionsLoading(false)
    }
  }

  useEffect(() => {
    void loadSuggestions()
  }, [])

  const acceptSuggestion = async (suggestion: SttCorrectionSuggestion) => {
    const exists = config.stt_corrections.some(
      (item) => item.from === suggestion.wrong_text && item.to === suggestion.correct_text,
    )
    const nextConfig = {
      ...config,
      stt_correction_enabled: true,
      stt_corrections: exists
        ? config.stt_corrections
        : [
            ...config.stt_corrections,
            { from: suggestion.wrong_text, to: suggestion.correct_text, enabled: true },
          ],
    }
    try {
      await saveAppConfig(nextConfig)
      updateConfig(nextConfig)
      setSavedConfig(nextConfig)
      await markSttCorrectionSuggestion(suggestion.id, 'accepted')
      await loadSuggestions()
      toast.success('已添加纠错规则')
    } catch (err) {
      console.error('Failed to accept STT correction suggestion:', err)
      toast.error('未能添加纠错规则')
    }
  }

  const ignoreSuggestion = async (suggestion: SttCorrectionSuggestion) => {
    try {
      await markSttCorrectionSuggestion(suggestion.id, 'ignored')
      await loadSuggestions()
    } catch (err) {
      console.error('Failed to ignore STT correction suggestion:', err)
      toast.error('未能忽略建议')
    }
  }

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
    if (provider === 'local-whisper' || provider === 'cloud-opus' || provider === 'cloud')
      return null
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
      setSttErrorDetail(isVolcengineStt ? formatVolcengineErrorDetail(detail, t) : detail)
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
            if (
              provider !== 'local-whisper' &&
              provider !== 'cloud-opus' &&
              provider !== 'cloud' &&
              hasPlaceholderKey
            ) {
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
      <div className="border border-border rounded-[10px] px-3 py-3 space-y-3">
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <div className="text-[13px] font-medium text-text-primary">
              {t('settings.voiceProfileSlot')}
            </div>
            <p className="text-[11px] text-text-tertiary mt-1">
              {t('settings.voiceProfileSlotDesc')}
            </p>
          </div>
          <Toggle
            checked={config.voice_profile_enabled}
            onChange={(checked) => updateConfig({ voice_profile_enabled: checked })}
          />
        </div>

        {config.voice_profile_enabled && (
          <div className="space-y-3 pt-1">
            <FormField label={t('settings.voiceProfileInboxDir')}>
              <input
                type="text"
                value={config.voice_profile_inbox_dir}
                onChange={(e) => updateConfig({ voice_profile_inbox_dir: e.target.value })}
                placeholder={t('settings.voiceProfileInboxPlaceholder')}
                className="w-full px-3 py-2.5 bg-bg-secondary border border-border rounded-[10px] text-[13px] text-text-primary outline-none focus:border-border-focus transition-colors"
              />
              <p className="text-[11px] text-text-tertiary mt-1.5">
                {t('settings.voiceProfileInboxHint')}
              </p>
            </FormField>

            <div className="grid grid-cols-2 gap-3">
              <FormField label={t('settings.voiceProfileMinDuration')}>
                <div className="flex items-center gap-2">
                  <input
                    type="number"
                    min={1}
                    max={30}
                    step={0.5}
                    value={config.voice_profile_min_duration_seconds}
                    onChange={(e) =>
                      updateConfig({
                        voice_profile_min_duration_seconds: Number(e.target.value) || 3,
                      })
                    }
                    className="w-full px-3 py-2.5 bg-bg-secondary border border-border rounded-[10px] text-[13px] text-text-primary outline-none focus:border-border-focus transition-colors"
                  />
                  <span className="text-[12px] text-text-tertiary">s</span>
                </div>
              </FormField>

              <FormField label={t('settings.voiceProfileMinQuality')}>
                <div className="flex items-center gap-2">
                  <input
                    type="range"
                    min={0.1}
                    max={1}
                    step={0.05}
                    value={config.voice_profile_min_quality_score}
                    onChange={(e) =>
                      updateConfig({
                        voice_profile_min_quality_score: Number(e.target.value),
                      })
                    }
                    className="flex-1 accent-accent"
                  />
                  <span className="text-[12px] text-text-secondary font-mono w-9 text-right">
                    {config.voice_profile_min_quality_score.toFixed(2)}
                  </span>
                </div>
              </FormField>
            </div>
          </div>
        )}
      </div>

      <div className="border border-border rounded-[10px] px-3 py-3 space-y-3">
        <div className="flex items-center justify-between gap-3">
          <div>
            <div className="text-[13px] font-medium text-text-primary">纠错建议</div>
            <p className="text-[11px] text-text-tertiary">
              修改历史文字后可在此确认。确认后的替换规则会用于这台电脑上的后续听写。
            </p>
          </div>
          <button
            onClick={loadSuggestions}
            disabled={suggestionsLoading}
            className="px-2.5 py-1.5 rounded-[8px] text-[11px] text-text-secondary bg-bg-primary border border-border cursor-pointer disabled:opacity-50"
          >
            {suggestionsLoading ? '读取中' : '刷新'}
          </button>
        </div>

        {suggestions.length === 0 ? (
          <p className="text-[12px] text-text-secondary">暂无待确认的纠错建议。</p>
        ) : (
          <div className="space-y-2">
            {suggestions.map((suggestion) => (
              <div
                key={suggestion.id}
                className="rounded-[10px] bg-bg-secondary border border-border px-3 py-2.5 space-y-2"
              >
                <div className="grid gap-1 text-[12px]">
                  <p className="text-text-tertiary">
                    原文 <span className="text-text-secondary">({suggestion.source_count}x)</span>
                  </p>
                  <p className="text-text-primary whitespace-pre-wrap break-words">
                    {suggestion.wrong_text}
                  </p>
                  <p className="text-text-tertiary">更正为</p>
                  <p className="text-text-primary whitespace-pre-wrap break-words">
                    {suggestion.correct_text}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    onClick={() => acceptSuggestion(suggestion)}
                    className="inline-flex items-center gap-1.5 rounded-[8px] px-2.5 py-1.5 text-[11px] text-white bg-accent border-none cursor-pointer"
                  >
                    <Plus size={12} />
                    确认添加
                  </button>
                  <button
                    onClick={() => ignoreSuggestion(suggestion)}
                    className="inline-flex items-center gap-1.5 rounded-[8px] px-2.5 py-1.5 text-[11px] text-text-secondary bg-bg-primary border border-border cursor-pointer"
                  >
                    <Ban size={12} />
                    忽略
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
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
