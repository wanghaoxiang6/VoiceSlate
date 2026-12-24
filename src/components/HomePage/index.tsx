import { Growth } from '../Growth'
import { useState } from 'react'
import { Mic, TimerReset, Text, Gauge, Clock3, Camera } from 'lucide-react'
import { useAppStore } from '../../stores/appStore'
import { formatHotkeyLabel } from '../../lib/hotkey'
import { formatCurrency, formatDuration, formatInteger, formatPace } from '../../lib/history'
import { COMMAND_EXAMPLES, detectCommandIntent } from '../../lib/nlpCommands'
import { getPromptModeLabel } from '../../lib/promptModes'
import {
  captureScreenshot,
  getConfig,
  isTauriRuntime,
  runTextCommand,
  updateConfig as persistConfig,
} from '../../lib/tauri'
import { Toggle } from '../Settings/shared/Toggle'
import { toast } from '../Toast'

export function HomePage() {
  const config = useAppStore((s) => s.config)
  const updateStoreConfig = useAppStore((s) => s.updateConfig)
  const history = useAppStore((s) => s.history)
  const historyStats = useAppStore((s) => s.historyStats)
  const [commandText, setCommandText] = useState('')
  const [commandRunning, setCommandRunning] = useState(false)
  const [autoIntentSaving, setAutoIntentSaving] = useState(false)
  const [screenshotRunning, setScreenshotRunning] = useState(false)

  const displayHotkey = formatHotkeyLabel(config.hotkey)
  const translateHotkeyLabel = formatHotkeyLabel(config.translate_hotkey)
  const promptHotkeyLabel = formatHotkeyLabel(config.prompt_hotkey)
  const askHotkeyLabel = formatHotkeyLabel(config.ask_hotkey)
  const screenshotHotkeyLabel = formatHotkeyLabel(config.screenshot_hotkey)
  const isZh = config.ui_language === 'zh'
  const isDesktopRuntime = isTauriRuntime()

  const now = new Date()
  const today = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(
    now.getDate(),
  ).padStart(2, '0')}`
  const todayCount = history.filter((h) => h.created_at.startsWith(today)).length

  const promptModeLabel = getPromptModeLabel(config.prompt_mode, isZh)
  const detectedIntent = config.auto_intent_enabled ? detectCommandIntent(commandText) : null
  const commandExamples = COMMAND_EXAMPLES.map((example) => (isZh ? example.zh : example.en))

  const usageHint =
    config.hotkey_mode === 'toggle'
      ? isZh
        ? `按一次 ${displayHotkey} 开始录音，再按一次结束并输出文字。`
        : `Press ${displayHotkey} once to start recording, then press it again to stop and transcribe.`
      : isZh
        ? `按住 ${displayHotkey} 说话，松开后自动输出文字。`
        : `Hold ${displayHotkey} to record and release it to transcribe.`

  const statsCards = [
    {
      icon: TimerReset,
      label: isZh ? '总录音次数' : 'Total recordings',
      value: formatInteger(historyStats.total_entries || history.length),
    },
    {
      icon: Clock3,
      label: isZh ? '今日录音' : 'Today',
      value: formatInteger(todayCount),
    },
    {
      icon: Text,
      label: isZh ? '当前输出风格' : 'Current output style',
      value: promptModeLabel,
    },
  ]

  const usageStats = [
    {
      icon: TimerReset,
      label: isZh ? '总口述时间' : 'Total dictation time',
      value: formatDuration(historyStats.total_duration_ms, isZh),
    },
    {
      icon: Text,
      label: isZh ? '累计字数' : 'Total characters',
      value: formatInteger(historyStats.total_characters),
    },
    {
      icon: Clock3,
      label: isZh ? '节约时间' : 'Estimated time saved',
      value: formatDuration(historyStats.estimated_saved_ms, isZh),
    },
    {
      icon: Gauge,
      label: isZh ? '平均口述速度' : 'Average pace',
      value: formatPace(historyStats.average_chars_per_minute, isZh),
    },
  ]

  const commandFeedback = autoIntentSaving
    ? isZh
      ? '正在保存自动识别设置...'
      : 'Saving automatic intent setting...'
    : detectedIntent === 'translate'
      ? isZh
        ? '已识别为翻译命令。'
        : 'Detected as a translation command.'
      : detectedIntent === 'prompt'
        ? isZh
          ? '已识别为 Prompt 命令。'
          : 'Detected as a prompt command.'
        : detectedIntent === 'ask'
          ? isZh
            ? '已识别为弹窗问答命令。'
            : 'Detected as a quick ask command.'
          : detectedIntent === 'screenshot'
            ? isZh
              ? '已识别为截图命令。'
              : 'Detected as a screenshot command.'
            : !config.auto_intent_enabled
              ? isZh
                ? `当前快捷动作：翻译 ${translateHotkeyLabel}，Prompt ${promptHotkeyLabel}，弹窗问答 ${askHotkeyLabel}，截图 ${screenshotHotkeyLabel}。`
                : `Current shortcuts: Translate ${translateHotkeyLabel}, Prompt ${promptHotkeyLabel}, Quick Ask ${askHotkeyLabel}, Screenshot ${screenshotHotkeyLabel}.`
              : isZh
                ? '也可以直接说“把这句话翻译成英文”或“帮我截个图”。'
                : 'You can also say “translate this into English” or “take a screenshot”.'

  const handleAutoIntentToggle = async (checked: boolean) => {
    const previous = config.auto_intent_enabled
    updateStoreConfig({ auto_intent_enabled: checked })
    if (!isDesktopRuntime) return
    setAutoIntentSaving(true)
    try {
      const latestConfig = await getConfig()
      await persistConfig({ ...latestConfig, auto_intent_enabled: checked })
    } catch (error) {
      console.error('Failed to persist auto intent setting:', error)
      updateStoreConfig({ auto_intent_enabled: previous })
    } finally {
      setAutoIntentSaving(false)
    }
  }

  const handleRunCommand = async () => {
    const text = commandText.trim()
    if (!text || commandRunning) return
    if (!isDesktopRuntime) {
      toast(
        isZh
          ? '本地预览里不会执行真实命令，请在 EXE 成品里测试。'
          : 'Local preview does not run live commands. Test this action inside the EXE build.',
      )
      return
    }
    setCommandRunning(true)
    try {
      await runTextCommand(text)
      setCommandText('')
    } catch (error) {
      console.error('Failed to run text command:', error)
    } finally {
      setCommandRunning(false)
    }
  }

  const handleCaptureScreenshot = async () => {
    if (screenshotRunning) return
    if (!isDesktopRuntime) {
      toast(
        isZh
          ? '本地预览里不会真正截图，请在 EXE 成品里测试。'
          : 'Local preview does not capture real screenshots. Test this action inside the EXE build.',
      )
      return
    }
    setScreenshotRunning(true)
    try {
      await captureScreenshot()
    } catch (error) {
      console.error('Failed to capture screenshot:', error)
      toast.error(isZh ? '截图失败' : 'Screenshot failed')
    } finally {
      setScreenshotRunning(false)
    }
  }

  return (
    <div className="home-plain-shell p-6">
      <div className="mx-auto max-w-[1120px] space-y-6">
        <section className="jelly-card home-bubble-soft rounded-[22px] border border-border bg-bg-primary px-6 py-6 shadow-sm">
          <div className="inline-flex items-center gap-3 rounded-full border border-border bg-bg-secondary px-4 py-3 text-[15px] font-semibold text-text-primary">
            <Mic size={18} className="text-accent" />
            {isZh ? '欢迎使用 VoiceSlate' : 'Welcome to VoiceSlate'}
          </div>
          <p className="app-body-copy mt-5 max-w-[760px]">{usageHint}</p>
        </section>

        <Growth home />
        <section className="jelly-card home-bubble-strong rounded-[22px] border border-border bg-bg-primary px-6 py-6 shadow-sm">
          <div className="flex items-start justify-between gap-4">
            <div className="space-y-6">
              <div>
                <h2 className="app-section-title text-text-primary">
                  {isZh ? '自动意图识别' : 'Automatic routing'}
                </h2>
                <p className="app-body-copy mt-2 max-w-[820px]">
                  {isZh
                    ? '开启后，语音和文本会自动判断是普通输入、翻译、Prompt 生成、弹窗问答还是截图；关闭后恢复普通口述。'
                    : 'When enabled, voice and text can route into dictation, translation, prompt generation, quick ask, or screenshot.'}
                </p>
              </div>

              <div>
                <h3 className="app-subsection-title text-text-primary">
                  {isZh ? '自然语言命令' : 'Natural language command'}
                </h3>
                <p className="app-body-copy mt-2 max-w-[820px]">
                  {isZh
                    ? '现在可以直接输入或口述翻译、Prompt 生成、弹窗问答、截图命令，后端会走和快捷键相同的动作链。'
                    : 'Type or dictate translation, prompt, quick ask, or screenshot requests and VoiceSlate will route them through the same action chain as your hotkeys.'}
                </p>
              </div>
            </div>

            <div className="shrink-0 pt-2">
              <Toggle checked={config.auto_intent_enabled} onChange={handleAutoIntentToggle} />
            </div>
          </div>

          <div className="mt-6 space-y-4">
            <textarea
              value={commandText}
              onChange={(e) => setCommandText(e.target.value)}
              placeholder={
                config.auto_intent_enabled
                  ? commandExamples[0]
                  : isZh
                    ? '把这句话翻译成英文：今天下午三点开会'
                    : 'Translate this into English: We have a meeting at 3pm today.'
              }
              className="ui-input-focus min-h-[144px] w-full resize-y rounded-[18px] border border-border bg-bg-secondary px-4 py-4 text-[15px] leading-8 text-text-primary outline-none"
            />

            <p className="app-body-copy">{commandFeedback}</p>

            <div className="flex flex-wrap items-center justify-end gap-3">
              <button
                onClick={handleCaptureScreenshot}
                disabled={screenshotRunning}
                className="jelly-btn app-button-secondary home-bubble-soft min-h-[42px] rounded-[14px] px-5 py-2.5 text-[14px] font-medium"
              >
                <Camera size={15} />
                {screenshotRunning
                  ? isZh
                    ? '截图中...'
                    : 'Capturing...'
                  : isZh
                    ? '一键截图'
                    : 'Screenshot'}
              </button>
              <button
                onClick={handleRunCommand}
                disabled={commandRunning || !commandText.trim()}
                className="jelly-btn-accent app-button-primary home-bubble-soft min-h-[42px] rounded-[14px] px-5 py-2.5 text-[14px] font-medium"
              >
                {commandRunning
                  ? isZh
                    ? '运行中...'
                    : 'Running...'
                  : isZh
                    ? '运行命令'
                    : 'Run command'}
              </button>
            </div>

            <div className="flex flex-wrap gap-2">
              {commandExamples.map((example) => (
                <button
                  key={example}
                  onClick={() => setCommandText(example)}
                  className="jelly-btn app-pill-button home-bubble-soft px-4 py-2 text-[13px]"
                >
                  {example}
                </button>
              ))}
            </div>

            <div className="jelly-card home-bubble-soft rounded-[16px] border border-border bg-bg-secondary/65 px-4 py-4 text-[14px] text-text-secondary">
              {isZh
                ? `当前快捷动作：翻译 ${translateHotkeyLabel}，Prompt ${promptHotkeyLabel}，弹窗问答 ${askHotkeyLabel}，截图 ${screenshotHotkeyLabel}。`
                : `Current shortcuts: Translate ${translateHotkeyLabel}, Prompt ${promptHotkeyLabel}, Quick Ask ${askHotkeyLabel}, Screenshot ${screenshotHotkeyLabel}.`}
            </div>
          </div>
        </section>

        <section className="grid gap-4 md:grid-cols-3">
          {statsCards.map((card) => (
            <div
              key={card.label}
              className="jelly-card home-bubble-strong rounded-[20px] border border-border bg-bg-primary px-6 py-6 shadow-sm"
            >
              <div className="mb-4 flex items-center gap-2 text-text-tertiary">
                <card.icon size={15} />
                <p className="app-stat-label">{card.label}</p>
              </div>
              <p className="app-stat-value">
                {card.value}
              </p>
            </div>
          ))}
        </section>

        <section className="jelly-card home-bubble-strong rounded-[22px] border border-border bg-bg-primary px-6 py-6 shadow-sm">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h2 className="app-section-title text-text-primary">
                {isZh ? '使用统计' : 'Usage overview'}
              </h2>
              <p className="app-body-copy mt-2">
                {isZh
                  ? '节约时间为本地估算，基于历史记录计算。'
                  : 'Time saved and usage totals are estimated locally from your history.'}
              </p>
            </div>
            <div className="inline-flex items-center gap-2 rounded-full border border-border bg-bg-secondary px-3 py-2 text-[13px] text-text-secondary">
              <Mic size={14} className="text-accent" />
              {config.stt_provider}
            </div>
          </div>

          <div className="mt-6 grid gap-3 md:grid-cols-2 xl:grid-cols-4">
            {usageStats.map((item) => (
              <div
                key={item.label}
                className="jelly-card home-bubble-soft rounded-[16px] border border-border bg-bg-secondary/60 p-4"
              >
                <div className="mb-3 flex items-center gap-2 text-text-tertiary">
                  <item.icon size={14} />
                  <p className="app-meta-label">{item.label}</p>
                </div>
                <p className="app-stat-value text-[22px]">
                  {item.value}
                </p>
              </div>
            ))}
          </div>

          <div className="mt-6 grid gap-3 md:grid-cols-2">
            <InfoCard
              title={isZh ? '当前服务路由' : 'Current routing'}
              rows={[
                { label: isZh ? 'STT 服务' : 'STT provider', value: config.stt_provider },
                { label: isZh ? 'LLM 服务' : 'LLM provider', value: config.llm_provider },
                { label: isZh ? '输出风格' : 'Output style', value: promptModeLabel },
              ]}
            />
            <InfoCard
              title={isZh ? '本月 API 估算' : 'This month API estimate'}
              rows={[
                {
                  label: isZh ? 'STT 时长' : 'STT duration',
                  value: formatDuration(historyStats.month_duration_ms, isZh),
                },
                {
                  label: isZh ? 'STT 费用' : 'STT cost',
                  value: formatCurrency(historyStats.month_stt_cost_cny, 'CNY'),
                },
                {
                  label: isZh ? 'LLM 输入 tokens' : 'LLM input tokens',
                  value: formatInteger(historyStats.month_llm_input_tokens),
                },
                {
                  label: isZh ? 'LLM 输出 tokens' : 'LLM output tokens',
                  value: formatInteger(historyStats.month_llm_output_tokens),
                },
              ]}
            />
          </div>
        </section>
      </div>
    </div>
  )
}

function InfoCard({
  title,
  rows,
}: {
  title: string
  rows: { label: string; value: string }[]
}) {
  return (
    <div className="jelly-card home-bubble-soft rounded-[18px] border border-border bg-bg-secondary/50 p-4">
      <p className="text-[14px] font-medium text-text-primary">{title}</p>
      <div className="mt-3 space-y-2">
        {rows.map((row) => (
          <div
            key={row.label}
            className="jelly-btn home-bubble-soft flex items-center justify-between rounded-[12px] border border-border bg-bg-primary px-3 py-3"
          >
            <span className="text-[12px] text-text-tertiary">{row.label}</span>
            <span className="text-[12px] font-medium text-text-primary">{row.value}</span>
          </div>
        ))}
      </div>
    </div>
  )
}
