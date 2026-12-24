import { useState, useCallback, useEffect, useRef } from 'react'
import { useTranslation } from 'react-i18next'
import { useAppStore } from '../../stores/appStore'
import type { HotkeyMode, OutputMode, Theme } from '../../stores/appStore'
import {
  updateHotkey,
  pauseHotkey,
  resumeHotkey,
  checkAccessibilityPermission,
  requestAccessibilityPermission,
} from '../../lib/tauri'
import { SegmentedControl } from './shared/SegmentedControl'
import { Toggle } from './shared/Toggle'
import { formatHotkeyLabel } from '../../lib/hotkey'

const STANDALONE_KEYS = new Set([
  'Space',
  'Tab',
  'Enter',
  'Backspace',
  'Escape',
  'Delete',
  'Insert',
  'Home',
  'End',
  'PageUp',
  'PageDown',
  'Up',
  'Down',
  'Left',
  'Right',
  'F1',
  'F2',
  'F3',
  'F4',
  'F5',
  'F6',
  'F7',
  'F8',
  'F9',
  'F10',
  'F11',
  'F12',
])

const SINGLE_SIDE_KEYS: Record<string, string> = {
  AltRight: 'AltRight',
  AltLeft: 'AltLeft',
  ControlRight: 'ControlRight',
  ControlLeft: 'ControlLeft',
}

function HotkeyRecorder({
  value,
  onConfirmValue,
  liveRegister = false,
}: {
  value: string
  onConfirmValue: (hotkey: string) => void
  liveRegister?: boolean
}) {
  const { t } = useTranslation()
  const [recording, setRecording] = useState(false)
  const [pending, setPending] = useState<string | null>(null)
  const [modifierHint, setModifierHint] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const autoConfirmTimer = useRef<ReturnType<typeof setTimeout> | null>(null)

  const confirmHotkey = useCallback(
    (hotkey: string) => {
      setRecording(false)
      setError(null)
      setModifierHint(null)
      if (!liveRegister) {
        onConfirmValue(hotkey)
        setPending(null)
        return
      }
      updateHotkey(hotkey)
        .then(() => {
          onConfirmValue(hotkey)
          setPending(null)
        })
        .catch((e) => {
          setError(String(e))
          setPending(null)
          resumeHotkey().catch(() => {})
        })
    },
    [liveRegister, onConfirmValue],
  )

  const handleKeyDown = useCallback(
    (e: KeyboardEvent) => {
      e.preventDefault()
      e.stopPropagation()

      const sideKey = SINGLE_SIDE_KEYS[e.code]
      if (sideKey) {
        setModifierHint(null)
        setPending(sideKey)
        if (autoConfirmTimer.current) clearTimeout(autoConfirmTimer.current)
        autoConfirmTimer.current = setTimeout(() => {
          confirmHotkey(sideKey)
        }, 600)
        return
      }

      const parts: string[] = []
      if (e.ctrlKey) parts.push('Ctrl')
      if (e.altKey) parts.push('Alt')
      if (e.shiftKey) parts.push('Shift')
      if (e.metaKey) parts.push('Meta')

      if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) {
        setModifierHint(parts.length > 0 ? `${parts.join('+')}+...` : null)
        return
      }

      setModifierHint(null)

      const keyMap: Record<string, string> = {
        ' ': 'Space',
        Tab: 'Tab',
        Enter: 'Enter',
        Backspace: 'Backspace',
        Escape: 'Escape',
        Delete: 'Delete',
        Insert: 'Insert',
        Home: 'Home',
        End: 'End',
        PageUp: 'PageUp',
        PageDown: 'PageDown',
        ArrowUp: 'Up',
        ArrowDown: 'Down',
        ArrowLeft: 'Left',
        ArrowRight: 'Right',
      }

      let keyName = keyMap[e.key] || e.key
      if (keyName.length === 1) keyName = keyName.toUpperCase()

      if (parts.length === 0 && !STANDALONE_KEYS.has(keyName)) return

      parts.push(keyName)
      const combo = parts.join('+')
      setPending(combo)

      if (autoConfirmTimer.current) clearTimeout(autoConfirmTimer.current)
      autoConfirmTimer.current = setTimeout(() => {
        confirmHotkey(combo)
      }, 1500)
    },
    [confirmHotkey],
  )

  const handleKeyUp = useCallback(() => {
    setModifierHint(null)
  }, [])

  useEffect(() => {
    if (!recording) return
    window.addEventListener('keydown', handleKeyDown, true)
    window.addEventListener('keyup', handleKeyUp, true)
    return () => {
      window.removeEventListener('keydown', handleKeyDown, true)
      window.removeEventListener('keyup', handleKeyUp, true)
      if (autoConfirmTimer.current) clearTimeout(autoConfirmTimer.current)
    }
  }, [recording, handleKeyDown, handleKeyUp])

  const handleClick = () => {
    if (recording && pending) {
      if (autoConfirmTimer.current) clearTimeout(autoConfirmTimer.current)
      confirmHotkey(pending)
    } else if (recording) {
      setRecording(false)
      setPending(null)
      setModifierHint(null)
      if (autoConfirmTimer.current) clearTimeout(autoConfirmTimer.current)
      if (liveRegister) {
        resumeHotkey().catch(() => {})
      }
    } else {
      if (liveRegister) {
        pauseHotkey().catch(() => {})
      }
      setRecording(true)
      setPending(null)
      setError(null)
    }
  }

  return (
    <div>
      <button
        onClick={handleClick}
        className={`w-full px-3 py-2.5 rounded-[10px] text-[13px] font-mono text-left border transition-colors cursor-pointer ${
          recording
            ? 'jelly-btn bg-bg-tertiary border-text-secondary text-text-primary ring-2 ring-text-secondary/20'
            : 'jelly-btn bg-bg-secondary border-transparent text-text-primary hover:border-border'
        }`}
      >
        {recording
          ? pending
            ? formatHotkeyLabel(pending)
            : modifierHint || t('settings.pressKeyCombination')
          : formatHotkeyLabel(value)}
      </button>
      {recording && pending && (
        <p className="text-[11px] text-text-tertiary mt-1.5">{t('settings.clickToConfirm')}</p>
      )}
      {error && <p className="text-[11px] text-error mt-1.5">{error}</p>}
    </div>
  )
}

export function GeneralPane() {
  const config = useAppStore((s) => s.config)
  const updateConfig = useAppStore((s) => s.updateConfig)
  const { t } = useTranslation()
  const isMac =
    typeof navigator !== 'undefined' && navigator.platform.toUpperCase().indexOf('MAC') >= 0
  const isZh = config.ui_language === 'zh'
  const [a11yTrusted, setA11yTrusted] = useState<boolean | null>(null)

  useEffect(() => {
    if (isMac && config.output_mode === 'keyboard') {
      checkAccessibilityPermission().then(setA11yTrusted)
      const onFocus = () => checkAccessibilityPermission().then(setA11yTrusted)
      window.addEventListener('focus', onFocus)
      return () => window.removeEventListener('focus', onFocus)
    }
  }, [isMac, config.output_mode])

  const handleGrantPermission = useCallback(async () => {
    await requestAccessibilityPermission()
    const trusted = await checkAccessibilityPermission()
    setA11yTrusted(trusted)
  }, [])

  return (
    <div className="space-y-6">
      <Section title={t('settings.hotkey')}>
        <HotkeyRecorder
          value={config.hotkey}
          onConfirmValue={(hotkey) => updateConfig({ hotkey })}
          liveRegister
        />
        <div className="mt-3">
          <SegmentedControl
            options={[
              { value: 'hold', label: t('settings.holdToTalk') },
              { value: 'toggle', label: t('settings.toggleOnOff') },
            ]}
            value={config.hotkey_mode}
            onChange={(v) => updateConfig({ hotkey_mode: v as HotkeyMode })}
          />
        </div>
      </Section>

      <Section title={isZh ? '快捷动作' : 'Quick actions'}>
        <div className="space-y-4">
          <p className="text-[12px] text-text-secondary">
            {isZh
              ? '翻译、Prompt、问答和截图快捷键彼此不能重复；停止快捷键可以和开始快捷键相同，也可以单独配置。'
              : 'Translate, prompt, ask, and screenshot shortcuts must stay unique. The stop shortcut may match a start shortcut or use a separate key.'}
          </p>
          <HotkeySettingRow
            label={isZh ? '翻译快捷键' : 'Translate hotkey'}
            hint={
              isZh
                ? '按下后录音，结束时直接输出翻译结果。'
                : 'Record with a translation action and output the translated result.'
            }
          >
            <HotkeyRecorder
              value={config.translate_hotkey}
              onConfirmValue={(hotkey) => updateConfig({ translate_hotkey: hotkey })}
            />
          </HotkeySettingRow>
          <HotkeySettingRow
            label={isZh ? 'Prompt 快捷键' : 'Prompt hotkey'}
            hint={
              isZh
                ? '按下后录音，结束时输出更适合 AI 的 Prompt。'
                : 'Record with a prompt-adapter action for Codex or Claude style output.'
            }
          >
            <HotkeyRecorder
              value={config.prompt_hotkey}
              onConfirmValue={(hotkey) => updateConfig({ prompt_hotkey: hotkey })}
            />
          </HotkeySettingRow>
          <HotkeySettingRow
            label={isZh ? '弹窗问答快捷键' : 'Quick ask hotkey'}
            hint={
              isZh
                ? '按下后录音，结束时在前端弹窗显示回答。'
                : 'Record a question and show the answer in a popup instead of typing it.'
            }
          >
            <HotkeyRecorder
              value={config.ask_hotkey}
              onConfirmValue={(hotkey) => updateConfig({ ask_hotkey: hotkey })}
            />
          </HotkeySettingRow>
          <HotkeySettingRow
            label={isZh ? '截图快捷键' : 'Screenshot hotkey'}
            hint={
              isZh
                ? '按下后进入区域截图框选；完成后图片会直接进入剪贴板，同时保存到本地截图目录。'
                : 'Open region capture, then copy the image to your clipboard and save a local backup.'
            }
          >
            <HotkeyRecorder
              value={config.screenshot_hotkey}
              onConfirmValue={(hotkey) => updateConfig({ screenshot_hotkey: hotkey })}
            />
          </HotkeySettingRow>
          <HotkeySettingRow
            label={isZh ? '停止快捷键' : 'Stop hotkey'}
            hint={
              isZh
                ? '录音中按它可以立即结束；也支持再次按开始键结束，两种方式可同时存在。'
                : 'Stops an active recording immediately. You can still stop by pressing the start key again.'
            }
          >
            <HotkeyRecorder
              value={config.stop_hotkey}
              onConfirmValue={(hotkey) => updateConfig({ stop_hotkey: hotkey })}
            />
          </HotkeySettingRow>
        </div>
      </Section>

      <Section title={t('settings.outputMode')}>
        <SegmentedControl
          options={[
            { value: 'keyboard', label: t('settings.keyboardSimulation') },
            { value: 'clipboard', label: t('settings.clipboardPaste') },
          ]}
          value={config.output_mode}
          onChange={(v) => updateConfig({ output_mode: v as OutputMode })}
        />
      </Section>

      <Section title={isZh ? '主题模式' : 'Theme'}>
        <div className="ui-settings-group space-y-2">
          <SegmentedControl
            options={[
              { value: 'light', label: isZh ? '白天模式' : 'Light' },
              { value: 'dark', label: isZh ? '黑夜模式' : 'Dark' },
              { value: 'system', label: isZh ? '跟随系统' : 'System' },
            ]}
            value={config.theme}
            onChange={(value) => updateConfig({ theme: value as Theme })}
          />
          <p className="text-[12px] text-text-secondary">
            {isZh
              ? '在 EXE 客户端里切换浅色、深色，或跟随系统外观。保存后会立即生效。'
              : 'Choose light, dark, or follow the system appearance in the desktop app.'}
          </p>
        </div>
      </Section>

      <Section title={isZh ? '长期学习与声纹' : 'Learning & voice identity'}>
        <div className="space-y-2">
          <div className="ui-settings-group space-y-1.5">
            <Toggle
              checked={config.long_term_memory_enabled}
              onChange={(checked) => updateConfig({ long_term_memory_enabled: checked })}
              label={isZh ? '启用长期记忆' : 'Enable long-term memory'}
            />
            <p className="text-[11px] text-text-tertiary">
              {isZh
                ? '让 Prompt、问答和翻译优化从本地语料中学习你的长期偏好。'
                : 'Let prompt, ask, and translation enhancement learn your long-term preferences from local history.'}
            </p>
          </div>
          <div className="ui-settings-group space-y-1.5">
            <Toggle
              checked={config.voice_identity_enabled}
              onChange={(checked) => updateConfig({ voice_identity_enabled: checked })}
              label={isZh ? '启用账号绑定声纹' : 'Enable account-bound voice identity'}
            />
            <p className="text-[11px] text-text-tertiary">
              {isZh
                ? '优先把更像你的声音用于学习和个性化增强；不会直接改写基础 STT 原文。'
                : 'Prefer your own voice for learning and personalization without rewriting base STT output.'}
            </p>
          </div>
          <div className="ui-settings-group space-y-1">
            <p className="text-[13px] font-medium text-text-primary">
              {isZh ? '声纹同步模式' : 'Voice sync mode'}
            </p>
            <SegmentedControl
              options={[
                { value: 'local_only', label: isZh ? '仅本地' : 'Local only' },
                { value: 'cloud_backup', label: isZh ? '云备份' : 'Cloud backup' },
              ]}
              value={config.voice_sync_mode}
              onChange={(value) => updateConfig({ voice_sync_mode: value })}
            />
            <p className="text-[11px] text-text-tertiary">
              {isZh
                ? 'Free 默认本地；Pro 可切到云备份模式。'
                : 'Free stays local by default; Pro can switch to cloud-backup mode.'}
            </p>
          </div>
        </div>
      </Section>

      {isMac && config.output_mode === 'keyboard' && a11yTrusted !== null && (
        <Section title={t('settings.accessibilityPermission')}>
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <span
                className={`w-2 h-2 rounded-full ${a11yTrusted ? 'bg-green-500' : 'bg-amber-500'}`}
              />
              <span className="text-[13px] text-text-primary">
                {a11yTrusted
                  ? t('settings.accessibilityGranted')
                  : t('settings.accessibilityRequired')}
              </span>
            </div>
            {!a11yTrusted && (
              <button
                onClick={handleGrantPermission}
                className="px-3 py-1.5 text-[12px] font-medium text-white bg-accent rounded-full border-none cursor-pointer hover:bg-accent-hover transition-colors"
              >
                {t('settings.grantPermission')}
              </button>
            )}
          </div>
        </Section>
      )}

      <Section title={t('settings.maxRecordingDuration', 'Max Recording Duration')}>
        <div className="flex items-center gap-3">
          <input
            type="range"
            min={10}
            max={900}
            step={10}
            value={config.max_recording_seconds}
            onChange={(e) => updateConfig({ max_recording_seconds: Number(e.target.value) })}
            className="flex-1 accent-accent"
          />
          <span className="text-[13px] text-text-secondary font-mono w-12 text-right">
            {config.max_recording_seconds}s
          </span>
        </div>
      </Section>

      <Section title={isZh ? '自动识别' : 'Automatic routing'}>
        <div className="ui-settings-group space-y-3">
          <Toggle
            checked={config.auto_intent_enabled}
            onChange={(checked) => updateConfig({ auto_intent_enabled: checked })}
            label={
              isZh
                ? '允许语音和文本自动识别翻译、Prompt、问答和截图意图'
                : 'Allow voice and text to automatically detect translation, prompt, ask, and screenshot intents'
            }
          />
          <p className="text-[12px] text-text-secondary">
            {isZh
              ? '首页开关是主要入口；这里的设置会一起保存。显式快捷键始终优先，明确截图口令也不会被自动识别开关拦住。'
              : 'The Home page switch is the main entry point. Explicit hotkeys always win, and explicit screenshot commands still work independently.'}
          </p>
        </div>
      </Section>

      <Section title={isZh ? '长期记忆' : 'Long-term memory'}>
        <div className="ui-settings-group space-y-3">
          <Toggle
            checked={config.long_term_memory_enabled}
            onChange={(checked) => updateConfig({ long_term_memory_enabled: checked })}
            label={
              isZh
                ? '启用本地长期记忆，让 Prompt / 问答 / 翻译优化逐步更懂你'
                : 'Enable local long-term memory for prompt, ask, and translation refinement'
            }
          />
          <Toggle
            checked={config.project_memory_enabled}
            onChange={(checked) => updateConfig({ project_memory_enabled: checked })}
            label={
              isZh
                ? '启用项目决策记忆，保留产品偏好、取舍和已确认结论'
                : 'Enable project decision memory for product choices and confirmed decisions'
            }
          />
          <Toggle
            checked={config.ai_memory_summary_enabled}
            onChange={(checked) => updateConfig({ ai_memory_summary_enabled: checked })}
            label={
              isZh
                ? '允许少量 AI 记忆总结，把高价值语料提炼成结构化记忆卡片'
                : 'Allow lightweight AI memory summaries for high-value structured memory cards'
            }
          />
          <p className="text-[12px] text-text-secondary">
            {isZh
              ? '第一版不会改写原始语音转写，只会在 Prompt、弹窗问答和翻译优化时按相关性注入少量记忆。'
              : 'This first release does not rewrite raw dictation. It only injects a small amount of relevant memory into prompt, ask, and translation flows.'}
          </p>
        </div>
      </Section>

      <Section title={t('settings.other')}>
        <div className="ui-settings-group space-y-3">
          <Toggle
            checked={config.auto_start}
            onChange={(checked) => updateConfig({ auto_start: checked })}
            label={t('settings.launchAtStartup')}
          />
          {config.auto_start && (
            <Toggle
              checked={config.start_minimized}
              onChange={(checked) => updateConfig({ start_minimized: checked })}
              label={t('settings.startMinimized')}
            />
          )}
          <Toggle
            checked={config.capsule_auto_hide}
            onChange={(checked) => updateConfig({ capsule_auto_hide: checked })}
            label={t('settings.hideCapsuleWhenIdle')}
          />
        </div>
      </Section>
    </div>
  )
}

function HotkeySettingRow({
  label,
  hint,
  children,
}: {
  label: string
  hint: string
  children: React.ReactNode
}) {
  return (
    <div className="jelly-card ui-bubble-card rounded-[14px] border border-border bg-bg-secondary/60 p-3 space-y-2">
      <div>
        <p className="text-[13px] font-medium text-text-primary">{label}</p>
        <p className="text-[12px] text-text-secondary mt-1">{hint}</p>
      </div>
      {children}
    </div>
  )
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div>
      <h3 className="text-[11px] font-medium text-text-tertiary uppercase tracking-wider mb-2.5">
        {title}
      </h3>
      {children}
    </div>
  )
}
