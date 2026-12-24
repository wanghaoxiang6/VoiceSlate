import { BookOpen, Cpu, Sparkles, Wand2 } from 'lucide-react'
import { useAppStore } from '../../stores/appStore'

const RECIPES = {
  zh: [
    {
      title: 'Codex 任务适配',
      description:
        '先把你的需求直接口述出来，再让 VoiceSlate 自动整理成更适合 Codex 执行的任务说明。',
      tips: ['输出风格切到 Codex Prompt', '保留 AI 润色', '适合代码改动、调试、重构、评审'],
      icon: Wand2,
    },
    {
      title: 'Claude 长文分析',
      description:
        '当你需要让 Claude 做方案、分析、总结或写作时，把口述内容整理成更清晰的长上下文 brief。',
      tips: ['输出风格切到 Claude Prompt', '适合分析、总结、文档、方案对比'],
      icon: Sparkles,
    },
    {
      title: '本地输入法模式',
      description:
        '如果你只是想像输入法一样快速出字，就保持 Direct Text，让系统只做轻量整理和断句。',
      tips: ['输出风格切到 Direct Text', '速度优先', '适合聊天、搜索、短句输入'],
      icon: Cpu,
    },
  ],
  en: [
    {
      title: 'Codex task adapter',
      description:
        'Dictate the request naturally, then let VoiceSlate turn it into a more executable Codex task prompt.',
      tips: [
        'Set output style to Codex Prompt',
        'Keep AI polish enabled',
        'Great for code edits, debugging, refactors, and reviews',
      ],
      icon: Wand2,
    },
    {
      title: 'Claude long-context brief',
      description:
        'Turn spoken ideas into a clearer prompt for Claude when you want analysis, planning, summarization, or writing help.',
      tips: [
        'Set output style to Claude Prompt',
        'Best for analysis, summaries, docs, and comparisons',
      ],
      icon: Sparkles,
    },
    {
      title: 'Typing replacement mode',
      description:
        'If you mostly want fast text entry, keep Direct Text so the system behaves more like a polished dictation keyboard.',
      tips: [
        'Set output style to Direct Text',
        'Prioritize speed',
        'Best for chat, search, and short-form input',
      ],
      icon: Cpu,
    },
  ],
} as const

export function ScenesPane() {
  const isZh = useAppStore((s) => s.config.ui_language === 'zh')
  const recipes = isZh ? RECIPES.zh : RECIPES.en

  return (
    <div className="space-y-4">
      <p style={{ display: 'none' }}>scenes.signInToBrowse</p>
      <div className="jelly-card ui-bubble-card rounded-[10px] border border-border bg-bg-secondary/50 px-4 py-4">
        <div className="flex items-start gap-3">
          <BookOpen size={16} className="text-text-secondary mt-0.5 shrink-0" />
          <div className="space-y-1.5">
            <h2 className="text-[13px] font-medium text-text-primary">
              {isZh ? '使用场景建议' : 'Workflow recipes'}
            </h2>
            <p className="text-[12px] text-text-secondary leading-relaxed">
              {isZh
                ? '这页保留了原来的场景入口，但现在更偏向本地版实际可用的工作流建议。'
                : 'This keeps the original scene area in the UI, but now focuses on practical local-first workflows.'}
            </p>
          </div>
        </div>
      </div>

      <div className="space-y-3">
        {recipes.map(({ title, description, tips, icon: Icon }) => (
          <div
            key={title}
            className="jelly-card ui-bubble-card border border-border rounded-[10px] overflow-hidden"
          >
            <div className="px-4 py-3 bg-bg-secondary/50 border-b border-border">
              <div className="flex items-center gap-2">
                <Icon size={15} className="text-text-secondary" />
                <h3 className="text-[13px] font-medium text-text-primary">{title}</h3>
              </div>
            </div>
            <div className="px-4 py-4 space-y-3">
              <p className="text-[12px] text-text-secondary leading-relaxed">{description}</p>
              <div className="space-y-2">
                {tips.map((tip) => (
                  <div key={tip} className="text-[12px] text-text-primary">
                    {tip}
                  </div>
                ))}
              </div>
            </div>
          </div>
        ))}
      </div>
    </div>
  )
}
