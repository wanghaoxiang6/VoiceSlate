import { useAppStore } from '../../stores/appStore'
import { STT_PROVIDERS } from '../../lib/constants'
import { recoverSttApiKey, testSttConnection } from '../../lib/tauri'
import { CheckCircle2, XCircle, Loader2 } from 'lucide-react'

export function SttSetupStep() {
  const config = useAppStore((s) => s.config)
  const updateConfig = useAppStore((s) => s.updateConfig)
  const sttTestStatus = useAppStore((s) => s.sttTestStatus)
  const setSttTestStatus = useAppStore((s) => s.setSttTestStatus)
  const isLocal = config.stt_provider === 'local-whisper'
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

  const handleTest = async () => {
    setSttTestStatus('testing')
    try {
      const recoveredKey = await recoverKeyIfNeeded(config.stt_provider)
      const ok = await testSttConnection(recoveredKey ?? config.stt_api_key, config.stt_provider)
      setSttTestStatus(ok ? 'success' : 'error')
    } catch {
      setSttTestStatus('error')
    }
  }

  return (
    <div className="space-y-5">
      <Field label="Speech Recognition Service">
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
          }}
          className="w-full px-3 py-2.5 bg-bg-secondary border border-border rounded-[10px] text-[13px] text-text-primary outline-none focus:border-border-focus transition-colors"
        >
          {STT_PROVIDERS.map((p) => (
            <option key={p.value} value={p.value}>
              {p.label}
            </option>
          ))}
        </select>
      </Field>

      {isLocal ? (
        <Field label="Local STT">
          <div className="space-y-3 rounded-[10px] border border-border bg-bg-secondary px-3 py-3">
            <p className="text-[12px] text-text-secondary">
              Built-in Local Whisper is ready. No STT API key is required.
            </p>
            <button
              onClick={handleTest}
              disabled={sttTestStatus === 'testing'}
              className="px-4 py-2.5 bg-accent text-white rounded-[10px] text-[13px] border-none cursor-pointer hover:bg-accent-hover disabled:opacity-40 disabled:cursor-not-allowed transition-colors inline-flex items-center gap-1.5"
            >
              {sttTestStatus === 'testing' && <Loader2 size={14} className="animate-spin" />}
              Test
            </button>
            <TestStatusHint status={sttTestStatus} />
          </div>
        </Field>
      ) : (
        <Field label="API Key">
          <div className="flex gap-2">
            <input
              type="password"
              value={config.stt_api_key}
              onChange={(e) => {
                updateConfig({ stt_api_key: e.target.value })
                setSttTestStatus('idle')
              }}
              placeholder="Enter API Key..."
              className="flex-1 px-3 py-2.5 bg-bg-secondary border border-border rounded-[10px] text-[13px] text-text-primary outline-none focus:border-border-focus transition-colors"
            />
            <button
              onClick={handleTest}
              disabled={sttTestStatus === 'testing'}
              className="px-4 py-2.5 bg-accent text-white rounded-[10px] text-[13px] border-none cursor-pointer hover:bg-accent-hover disabled:opacity-40 disabled:cursor-not-allowed transition-colors flex items-center gap-1.5"
            >
              {sttTestStatus === 'testing' && <Loader2 size={14} className="animate-spin" />}
              Test
            </button>
          </div>
          <TestStatusHint status={sttTestStatus} />
        </Field>
      )}
    </div>
  )
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div>
      <label className="block text-[13px] font-medium text-text-secondary mb-2">{label}</label>
      {children}
    </div>
  )
}

function TestStatusHint({ status }: { status: string }) {
  if (status === 'success') {
    return (
      <p className="flex items-center gap-1 text-[12px] text-success mt-2">
        <CheckCircle2 size={13} /> Connection successful
      </p>
    )
  }
  if (status === 'error') {
    return (
      <p className="flex items-center gap-1 text-[12px] text-error mt-2">
        <XCircle size={13} /> Connection failed, please check your config
      </p>
    )
  }
  return null
}
