export interface CommandExample {
  zh: string
  en: string
}

export const COMMAND_EXAMPLES: CommandExample[] = [
  {
    zh: '把这句话翻译成英文：今天下午三点开会',
    en: 'Translate this into English: we have a meeting at 3pm today',
  },
  {
    zh: '生成 Codex prompt：修复设置页热键冲突',
    en: 'Generate a Codex prompt: fix the shortcut conflict on the settings page',
  },
  {
    zh: '弹窗问答：为什么这个接口一直 401',
    en: 'Quick ask: why does this endpoint keep returning 401',
  },
  {
    zh: '弹窗回答我：这段需求还缺什么',
    en: 'Answer this in a popup: what is still missing from this requirement?',
  },
  {
    zh: '请帮我截个图',
    en: 'Take a screenshot',
  },
]

const EXACT_SCREENSHOT_COMMANDS_ZH = new Set([
  '帮我截个图',
  '帮我截图',
  '请帮我截个图',
  '请帮我截图',
  '请截个图',
  '请截图',
  '截个图',
  '截图',
  '截屏',
  '截一张图',
  '截图给我看',
  '把当前页面截下来',
])

const EXACT_SCREENSHOT_COMMANDS_EN = new Set([
  'screenshot',
  'take a screenshot',
  'capture the screen',
  'capture screen',
])

function hasStandaloneTranslateSuffix(text: string, suffix: string): boolean {
  let start = 0
  while (start < text.length) {
    const index = text.indexOf(suffix, start)
    if (index === -1) {
      return false
    }

    if (!text.slice(0, index).endsWith('编')) {
      return true
    }

    start = index + suffix.length
  }

  return false
}

function hasTranslateVerb(text: string): boolean {
  return (
    /(翻译|translate|翻成|译为)/.test(text) ||
    hasStandaloneTranslateSuffix(text, '译成') ||
    hasStandaloneTranslateSuffix(text, '译为')
  )
}

function normalizeStandaloneCommand(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .replace(/[。．\.!！?？,，;；:：、~～]+$/g, '')
    .trim()
}

function hasScreenshotIntent(text: string): boolean {
  const normalized = normalizeStandaloneCommand(text)
  const compact = normalized.replace(/\s+/g, '')

  return EXACT_SCREENSHOT_COMMANDS_ZH.has(compact) || EXACT_SCREENSHOT_COMMANDS_EN.has(normalized)
}

export function detectCommandIntent(
  text: string,
): 'translate' | 'prompt' | 'ask' | 'screenshot' | null {
  const lowered = text.trim().toLowerCase()
  if (!lowered) return null
  if (
    lowered.startsWith('request type:') ||
    (lowered.includes('request type:') &&
      lowered.includes('task:') &&
      (lowered.includes('context:') || lowered.includes('scope:')))
  ) {
    return null
  }

  if (
    /^(把|请把|帮我把|翻译|请翻译|帮我翻译|将|请将|translate|please translate)/.test(lowered) &&
    hasTranslateVerb(lowered)
  ) {
    return 'translate'
  }

  if (
    !/(不需要生成\s*prompt|不用生成\s*prompt|不要生成\s*prompt|不是要生成\s*prompt)/.test(
      lowered,
    ) &&
    (/(生成\s*prompt|生成一个\s*prompt|生成一段\s*prompt|写一个\s*prompt|写个\s*prompt|写一段\s*prompt|改写成\s*prompt|整理成\s*prompt|转换成\s*prompt|prompt\s*生成|generate prompt|write a prompt|turn this into a prompt|convert this into a prompt)/.test(
      lowered,
    ) ||
      (/^(生成|写|改写|整理|转换|帮我把|请帮我把)/.test(lowered) &&
        /(prompt|提示词)/.test(lowered)) ||
      (/(帮我写|请帮我写|帮我生成|请生成)/.test(lowered) &&
        /(prompt|提示词)/.test(lowered)))
  ) {
    return 'prompt'
  }

  if (
    /^(弹窗问答|弹窗回答|弹窗回复|弹窗告诉我|用弹窗回答|快速问答|问一个|帮我问|直接问|请回答|回答一个|ask |quick ask)/.test(
      lowered,
    )
  ) {
    return 'ask'
  }

  if (hasScreenshotIntent(text)) {
    return 'screenshot'
  }

  return null
}
