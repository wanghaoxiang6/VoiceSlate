import { useEffect, useState } from 'react'
import {
  BrainCircuit,
  CircleUser,
  Cloud,
  Clock3,
  Database,
  Gauge,
  KeyRound,
  Mic,
  RefreshCcw,
  ShieldAlert,
  ShieldCheck,
  Text,
  TimerReset,
  Trash2,
} from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { useAuthStore } from '../../stores/authStore'
import type { VoiceIdentityCenter, VoiceProfileCard } from '../../stores/appStore'
import { formatCurrency, formatDuration, formatInteger, formatPace } from '../../lib/history'
import {
  deleteVoiceProfile,
  finalizeVoiceProfileEnrollment,
  getVoiceIdentityCenter,
  recordVoiceProfileSample,
  setVoiceProfileEnabled,
  setVoiceProfileSyncMode,
} from '../../lib/tauri'
import { toast } from '../Toast'

export function AccountPage() {
  const config = useAppStore((s) => s.config)
  const history = useAppStore((s) => s.history)
  const historyStats = useAppStore((s) => s.historyStats)
  const dictionary = useAppStore((s) => s.dictionary)
  const { user, plan } = useAuthStore()
  const isZh = config.ui_language === 'zh'

  const [voiceCenter, setVoiceCenter] = useState<VoiceIdentityCenter | null>(null)
  const [voiceLoading, setVoiceLoading] = useState(false)
  const [voiceBusyKey, setVoiceBusyKey] = useState<string | null>(null)

  const sttReady = config.stt_api_key.trim().length > 0
  const llmReady = config.llm_api_key.trim().length > 0
  const primaryProfile = voiceCenter?.profiles[0] ?? null

  async function loadVoiceCenter() {
    try {
      setVoiceLoading(true)
      setVoiceCenter(await getVoiceIdentityCenter())
    } catch (error) {
      console.error('Failed to load voice identity center:', error)
    } finally {
      setVoiceLoading(false)
    }
  }

  useEffect(() => {
    void loadVoiceCenter()
  }, [])

  const captureSample = async (sampleIndex: number) => {
    try {
      setVoiceBusyKey(`sample-${sampleIndex}`)
      await recordVoiceProfileSample({
        profileId: primaryProfile?.profile_id ?? null,
        sampleIndex,
        displayName: user?.name || user?.email || 'Voice profile',
        syncMode:
          plan === 'pro' && config.voice_sync_mode === 'cloud_backup'
            ? 'cloud_backup'
            : 'local_only',
      })
      await loadVoiceCenter()
      toast.success(isZh ? `样本 ${sampleIndex} 已录制` : `Sample ${sampleIndex} captured`)
    } catch (error) {
      console.error('Failed to capture voice sample:', error)
      toast.error(isZh ? '录制声纹样本失败' : 'Failed to capture voice sample')
    } finally {
      setVoiceBusyKey(null)
    }
  }

  const finalizeProfile = async (profile: VoiceProfileCard) => {
    try {
      setVoiceBusyKey('finalize')
      await finalizeVoiceProfileEnrollment(profile.profile_id)
      await loadVoiceCenter()
      toast.success(isZh ? '声纹已完成注册' : 'Voice profile enrolled')
    } catch (error) {
      console.error('Failed to finalize voice profile:', error)
      toast.error(isZh ? '声纹注册失败' : 'Voice enrollment failed')
    } finally {
      setVoiceBusyKey(null)
    }
  }

  const toggleProfile = async (profile: VoiceProfileCard) => {
    try {
      setVoiceBusyKey('toggle')
      await setVoiceProfileEnabled(profile.profile_id, !profile.enabled)
      await loadVoiceCenter()
    } catch (error) {
      console.error('Failed to update voice profile:', error)
      toast.error(isZh ? '更新声纹状态失败' : 'Failed to update voice profile')
    } finally {
      setVoiceBusyKey(null)
    }
  }

  const toggleSyncMode = async (profile: VoiceProfileCard) => {
    const nextMode = profile.sync_mode === 'cloud_backup' ? 'local_only' : 'cloud_backup'
    if (nextMode === 'cloud_backup' && plan !== 'pro') {
      toast.error(isZh ? '云备份属于 Pro 功能' : 'Cloud backup is a Pro feature')
      return
    }

    try {
      setVoiceBusyKey('sync')
      await setVoiceProfileSyncMode(profile.profile_id, nextMode)
      await loadVoiceCenter()
    } catch (error) {
      console.error('Failed to update voice sync mode:', error)
      toast.error(isZh ? '更新同步模式失败' : 'Failed to update sync mode')
    } finally {
      setVoiceBusyKey(null)
    }
  }

  const removeProfile = async (profile: VoiceProfileCard) => {
    if (
      !window.confirm(isZh ? '确定要删除当前声纹档案吗？' : 'Delete this voice profile?')
    ) {
      return
    }
    try {
      setVoiceBusyKey('delete')
      await deleteVoiceProfile(profile.profile_id)
      await loadVoiceCenter()
      toast.success(isZh ? '声纹档案已删除' : 'Voice profile deleted')
    } catch (error) {
      console.error('Failed to delete voice profile:', error)
      toast.error(isZh ? '删除声纹档案失败' : 'Failed to delete voice profile')
    } finally {
      setVoiceBusyKey(null)
    }
  }

  return (
    <div className="max-w-[560px] mx-auto py-8 px-6 space-y-5 text-[13px]">
      <div className="text-center mb-2">
        <div className="inline-flex items-center justify-center w-16 h-16 rounded-full bg-accent/10 mb-3">
          <CircleUser size={28} className="text-accent" />
        </div>
        <h1 className="text-[18px] font-semibold text-text-primary">
          {user ? (isZh ? '账户与个性化' : 'Account & personalization') : 'Local Edition'}
        </h1>
        <p className="text-text-secondary mt-1">
          {isZh
            ? '账号、长期记忆和声纹身份会在这里汇合。主链路仍然保持本地优先和可控。'
            : 'Account, long-term memory, and voice identity come together here while the main dictation path stays local-first and controllable.'}
        </p>
      </div>

      <section className="border border-border rounded-[14px] overflow-hidden bg-bg-primary">
        <SectionHeader icon={BrainCircuit} title={isZh ? '账号绑定声纹' : 'Account-bound voice identity'} />
        <div className="px-4 py-4 space-y-4">
          <div className="flex items-start justify-between gap-4">
            <div className="space-y-1">
              <p className="text-[13px] font-medium text-text-primary">
                {user
                  ? `${user.email} · ${plan === 'pro' ? 'Pro' : 'Free'}`
                  : isZh
                    ? '未登录：仅本机生效'
                    : 'Signed out: local-only mode'}
              </p>
              <p className="text-[12px] text-text-secondary leading-relaxed">
                {isZh
                  ? '录 3–5 段样本后，系统会优先把更像你的语音用于长期学习、Prompt、问答和翻译优化；它不会直接改写基础 STT 原文。'
                  : 'After 3–5 samples, VoiceSlate can prioritize your voice for long-term learning plus prompt, ask, and translation enhancement without rewriting raw STT output.'}
              </p>
            </div>
            <button
              onClick={() => void loadVoiceCenter()}
              className="inline-flex items-center gap-2 rounded-full border border-border px-3 py-2 text-[12px] text-text-primary hover:bg-bg-secondary"
            >
              <RefreshCcw size={13} className={voiceLoading ? 'animate-spin' : ''} />
              {isZh ? '刷新' : 'Refresh'}
            </button>
          </div>

          <div className="grid gap-3 md:grid-cols-2">
            <ProfilePill
              label={isZh ? '主状态' : 'Status'}
              value={primaryProfile?.enrollment_status || (isZh ? '未注册' : 'Not enrolled')}
            />
            <ProfilePill
              label={isZh ? '最近校验' : 'Last verification'}
              value={
                voiceCenter?.diagnostics.last_verification_status ||
                (isZh ? '未记录' : 'No record')
              }
            />
            <ProfilePill
              label={isZh ? '同步模式' : 'Sync mode'}
              value={primaryProfile?.sync_mode || voiceCenter?.sync_mode || config.voice_sync_mode}
            />
            <ProfilePill
              label={isZh ? '样本数' : 'Samples'}
              value={String(primaryProfile?.sample_count ?? 0)}
            />
          </div>

          <div className="rounded-[12px] border border-border bg-bg-secondary/50 px-3 py-3">
            <p className="text-[12px] font-medium text-text-primary">
              {isZh ? '录制声纹样本' : 'Capture voice samples'}
            </p>
            <div className="mt-3 flex flex-wrap gap-2">
              {[1, 2, 3].map((sampleIndex) => (
                <button
                  key={sampleIndex}
                  onClick={() => void captureSample(sampleIndex)}
                  disabled={voiceBusyKey !== null}
                  className="inline-flex items-center gap-2 rounded-full bg-accent px-4 py-2 text-[12px] font-medium text-white disabled:opacity-60"
                >
                  <Mic size={13} />
                  {voiceBusyKey === `sample-${sampleIndex}`
                    ? isZh
                      ? `录制样本 ${sampleIndex}...`
                      : `Recording sample ${sampleIndex}...`
                    : isZh
                      ? `样本 ${sampleIndex}`
                      : `Sample ${sampleIndex}`}
                </button>
              ))}
              <button
                onClick={() => primaryProfile && void finalizeProfile(primaryProfile)}
                disabled={!primaryProfile || primaryProfile.sample_count < 3 || voiceBusyKey !== null}
                className="inline-flex items-center gap-2 rounded-full border border-border px-4 py-2 text-[12px] text-text-primary disabled:opacity-60"
              >
                <ShieldCheck size={13} />
                {voiceBusyKey === 'finalize'
                  ? isZh
                    ? '生成声纹中...'
                    : 'Enrolling...'
                  : isZh
                    ? '完成注册'
                    : 'Finalize'}
              </button>
            </div>
          </div>

          {primaryProfile && (
            <div className="rounded-[12px] border border-border bg-bg-secondary/50 px-3 py-3 space-y-3">
              <div className="flex items-center justify-between gap-3">
                <div>
                  <p className="text-[13px] font-medium text-text-primary">
                    {primaryProfile.display_name}
                  </p>
                  <p className="text-[12px] text-text-secondary">
                    {isZh
                      ? 'Free 版可录 1 个主声纹；Pro 可以切到云备份模式。'
                      : 'Free supports 1 primary voice profile. Pro can switch to cloud backup mode.'}
                  </p>
                </div>
                <button
                  onClick={() => void toggleProfile(primaryProfile)}
                  disabled={voiceBusyKey !== null}
                  className="rounded-full border border-border px-3 py-1.5 text-[12px] text-text-primary disabled:opacity-60"
                >
                  {primaryProfile.enabled
                    ? isZh
                      ? '停用'
                      : 'Disable'
                    : isZh
                      ? '启用'
                      : 'Enable'}
                </button>
              </div>
              <div className="flex flex-wrap gap-2">
                <button
                  onClick={() => void toggleSyncMode(primaryProfile)}
                  disabled={voiceBusyKey !== null}
                  className="inline-flex items-center gap-2 rounded-full border border-border px-3 py-2 text-[12px] text-text-primary disabled:opacity-60"
                >
                  <Cloud size={13} />
                  {primaryProfile.sync_mode === 'cloud_backup'
                    ? isZh
                      ? '切回本地'
                      : 'Use local only'
                    : isZh
                      ? '切到云备份'
                      : 'Enable cloud backup'}
                </button>
                <button
                  onClick={() => void removeProfile(primaryProfile)}
                  disabled={voiceBusyKey !== null}
                  className="inline-flex items-center gap-2 rounded-full border border-red-400/20 px-3 py-2 text-[12px] text-red-500 disabled:opacity-60"
                >
                  <Trash2 size={13} />
                  {isZh ? '删除档案' : 'Delete profile'}
                </button>
              </div>
            </div>
          )}
        </div>
      </section>

      <div className="border border-border rounded-[10px] overflow-hidden">
        <InfoRow label={isZh ? 'STT 服务' : 'STT provider'} value={config.stt_provider} />
        <InfoRow label={isZh ? 'LLM 服务' : 'LLM provider'} value={config.llm_provider} />
        <InfoRow
          label={isZh ? '历史条目' : 'History entries'}
          value={formatInteger(historyStats.total_entries || history.length)}
        />
        <InfoRow
          label={isZh ? '词典条目' : 'Dictionary entries'}
          value={String(dictionary.length)}
        />
      </div>

      <div className="grid gap-3 md:grid-cols-2">
        <StatusCard
          icon={KeyRound}
          title={isZh ? '语音识别 Key' : 'Speech-to-text key'}
          status={sttReady ? (isZh ? '就绪' : 'Ready') : isZh ? '缺失' : 'Missing'}
          tone={sttReady ? 'good' : 'warn'}
          description={
            sttReady
              ? isZh
                ? '当前 STT 服务的 API Key 已保存在本机。'
                : 'An STT API key is saved locally for your current provider.'
              : isZh
                ? '测试语音输入前，请先在设置里补上 STT Key。'
                : 'Add an STT API key in Settings before testing voice input.'
          }
        />
        <StatusCard
          icon={KeyRound}
          title={isZh ? 'LLM Key' : 'LLM key'}
          status={llmReady ? (isZh ? '就绪' : 'Ready') : isZh ? '缺失' : 'Missing'}
          tone={llmReady ? 'good' : 'warn'}
          description={
            llmReady
              ? isZh
                ? '当前润色模型的 API Key 已保存在本机。'
                : 'An LLM API key is saved locally for your current provider.'
              : isZh
                ? '测试 AI 润色前，请先在设置里补上 LLM Key。'
                : 'Add an LLM API key in Settings before testing AI polish.'
          }
        />
      </div>

      <div className="border border-border rounded-[10px] overflow-hidden">
        <SectionHeader icon={Gauge} title={isZh ? '累计使用统计' : 'Usage summary'} />
        <div className="grid grid-cols-2 gap-px bg-border">
          <MiniStat
            icon={TimerReset}
            label={isZh ? '总口述时间' : 'Total dictation time'}
            value={formatDuration(historyStats.total_duration_ms, isZh)}
          />
          <MiniStat
            icon={Text}
            label={isZh ? '累计字数' : 'Total characters'}
            value={formatInteger(historyStats.total_characters)}
          />
          <MiniStat
            icon={Clock3}
            label={isZh ? '节约时间' : 'Estimated time saved'}
            value={formatDuration(historyStats.estimated_saved_ms, isZh)}
          />
          <MiniStat
            icon={Gauge}
            label={isZh ? '平均口速' : 'Average pace'}
            value={formatPace(historyStats.average_chars_per_minute, isZh)}
          />
        </div>
      </div>

      <div className="border border-border rounded-[10px] overflow-hidden">
        <SectionHeader icon={Clock3} title={isZh ? '本月 API 估算' : 'This month API estimate'} />
        <div className="grid grid-cols-2 gap-px bg-border">
          <MiniStat
            icon={TimerReset}
            label={isZh ? 'STT 时长' : 'STT duration'}
            value={formatDuration(historyStats.month_duration_ms, isZh)}
          />
          <MiniStat
            icon={Clock3}
            label={isZh ? 'STT 费用' : 'STT cost'}
            value={formatCurrency(historyStats.month_stt_cost_cny, 'CNY')}
          />
          <MiniStat
            icon={Text}
            label={isZh ? '输入 tokens' : 'Input tokens'}
            value={formatInteger(historyStats.month_llm_input_tokens)}
          />
          <MiniStat
            icon={Gauge}
            label={isZh ? 'LLM 费用' : 'LLM cost'}
            value={formatCurrency(historyStats.month_llm_cost_usd, 'USD')}
          />
        </div>
      </div>

      <div className="border border-border rounded-[10px] overflow-hidden">
        <SectionHeader icon={Database} title={isZh ? '数据存储' : 'Storage'} />
        <div className="px-4 py-4 space-y-2 text-text-secondary leading-relaxed">
          <p>
            {isZh
              ? '设置和 API Key 仍然保存在本机；声纹模板默认本地保存，可选切到云备份模式。'
              : 'Settings and API keys stay local. Voice profiles are local by default with optional cloud-backup mode.'}
          </p>
          <p>
            {isZh
              ? '长期记忆和项目记忆会优先从本地历史增量学习，不会把全部历史直接发给模型。'
              : 'Long-term and project memory continue to learn incrementally from local history instead of sending your full history to the model.'}
          </p>
        </div>
      </div>

      <div className="border border-border rounded-[10px] overflow-hidden">
        <SectionHeader icon={ShieldCheck} title={isZh ? '说明' : 'Notes'} />
        <div className="px-4 py-4 space-y-2 text-text-secondary leading-relaxed">
          <p>
            {isZh
              ? '声纹第一版优先用于“学习过滤”和“个性化增强”，并不承诺在多人重叠说话时 100% 只转写本人。'
              : 'V1 voice identity focuses on learning filters and personalization, not a 100% guarantee of single-speaker transcription during heavy overlap.'}
          </p>
          <p>
            {isZh
              ? '如果本地声纹引擎暂时不可用，主语音输入不会中断，系统会回退到普通流程。'
              : 'If the local voiceprint engine is unavailable, the main voice pipeline keeps working and falls back to the ordinary flow.'}
          </p>
        </div>
      </div>
    </div>
  )
}

function SectionHeader({
  icon: Icon,
  title,
}: {
  icon: typeof CircleUser
  title: string
}) {
  return (
    <div className="px-4 py-3 bg-bg-secondary/50 border-b border-border">
      <div className="flex items-center gap-2">
        <Icon size={15} className="text-text-secondary" />
        <h2 className="text-[13px] font-medium text-text-primary">{title}</h2>
      </div>
    </div>
  )
}

function ProfilePill({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-[12px] border border-border bg-bg-secondary/55 px-3 py-3">
      <p className="text-[11px] uppercase tracking-[0.18em] text-text-tertiary">{label}</p>
      <p className="mt-1 text-[13px] font-medium text-text-primary">{value}</p>
    </div>
  )
}

function InfoRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex justify-between px-4 py-3 border-b border-border last:border-b-0">
      <span className="text-text-secondary">{label}</span>
      <span className="text-text-primary">{value}</span>
    </div>
  )
}

function StatusCard({
  icon: Icon,
  title,
  status,
  tone,
  description,
}: {
  icon: typeof CircleUser
  title: string
  status: string
  tone: 'good' | 'warn'
  description: string
}) {
  const toneClass =
    tone === 'good'
      ? 'bg-green-500/10 text-green-600 border-green-500/20'
      : 'bg-amber-500/10 text-amber-600 border-amber-500/20'

  const StatusIcon = tone === 'good' ? ShieldCheck : ShieldAlert

  return (
    <div className="rounded-[10px] border border-border p-4 space-y-3">
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <Icon size={15} className="text-text-secondary" />
          <span className="text-[13px] font-medium text-text-primary">{title}</span>
        </div>
        <span
          className={`inline-flex items-center gap-1 rounded-full border px-2 py-1 text-[11px] ${toneClass}`}
        >
          <StatusIcon size={11} />
          {status}
        </span>
      </div>
      <p className="text-[12px] text-text-secondary leading-relaxed">{description}</p>
    </div>
  )
}

function MiniStat({
  icon: Icon,
  label,
  value,
}: {
  icon: typeof CircleUser
  label: string
  value: string
}) {
  return (
    <div className="bg-bg-primary px-4 py-4 space-y-1.5">
      <div className="flex items-center gap-2 text-text-secondary">
        <Icon size={13} />
        <span className="text-[11px]">{label}</span>
      </div>
      <p className="text-[16px] font-semibold text-text-primary">{value}</p>
    </div>
  )
}
