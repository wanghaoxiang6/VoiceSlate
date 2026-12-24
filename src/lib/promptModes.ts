import type { PromptMode, PromptRole } from '../stores/appStore'

export const PROMPT_MODE_OPTIONS: Array<{
  value: PromptMode
  label: string
  description: string
}> = [
  {
    value: 'direct',
    label: 'Direct Text',
    description: 'Clean dictation that behaves like a polished typing replacement.',
  },
  {
    value: 'codex',
    label: 'Codex Prompt',
    description: 'Turns speech into a structured coding task prompt with scope and validation.',
  },
  {
    value: 'claude',
    label: 'Claude Prompt',
    description: 'Turns speech into a clearer long-context brief for analysis or writing.',
  },
  {
    value: 'structured',
    label: 'Structured Brief',
    description: 'A general AI-ready brief with goals, context, and constraints.',
  },
]

export const PROMPT_ROLE_OPTIONS: Array<{
  value: PromptRole
  label: string
  description: string
  zhLabel: string
  zhDescription: string
}> = [
  {
    value: 'default',
    label: 'General',
    description: 'Keep the prompt broadly useful without adding a role-specific lens.',
    zhLabel: '通用',
    zhDescription: '保持通用型 Prompt，不额外加入特定角色视角。',
  },
  {
    value: 'software_engineer',
    label: 'Software Engineer',
    description: 'Emphasize implementation details, reproducibility, constraints, and validation.',
    zhLabel: '软件工程师',
    zhDescription: '更强调实现细节、复现路径、约束条件和验证方式。',
  },
  {
    value: 'product_manager',
    label: 'Product Manager',
    description: 'Emphasize user goals, scenarios, tradeoffs, scope, and success criteria.',
    zhLabel: '产品经理',
    zhDescription: '更强调用户目标、场景、取舍、范围和成功标准。',
  },
  {
    value: 'qa',
    label: 'QA / Testing',
    description: 'Emphasize repro steps, expected vs actual, edge cases, and regression coverage.',
    zhLabel: '测试 / QA',
    zhDescription: '更强调复现步骤、预期与实际、边界情况和回归覆盖。',
  },
  {
    value: 'researcher',
    label: 'Research Analyst',
    description: 'Emphasize assumptions, comparisons, evidence, sources, and open questions.',
    zhLabel: '研究分析',
    zhDescription: '更强调假设、对比、证据、来源和待确认问题。',
  },
]

export function getPromptModeLabel(mode: PromptMode | string | null | undefined, isZh: boolean) {
  switch (mode) {
    case 'ask':
      return isZh ? '弹窗问答' : 'Quick Ask'
    case 'codex':
      return isZh ? 'Codex Prompt' : 'Codex Prompt'
    case 'claude':
      return isZh ? 'Claude Prompt' : 'Claude Prompt'
    case 'structured':
      return isZh ? '结构化 Brief' : 'Structured Brief'
    case 'direct':
    default:
      return isZh ? '直接输入' : 'Direct Text'
  }
}

export function getPromptModeDescription(
  mode: PromptMode | string | null | undefined,
  isZh: boolean,
) {
  switch (mode) {
    case 'ask':
      return isZh
        ? '直接调用 AI 回答问题，并在前端弹出结果。'
        : 'Ask the AI directly and show the answer in a popup.'
    case 'codex':
      return isZh
        ? '把口述需求改写成更适合编码代理执行的任务说明。'
        : 'Rewrite speech into an execution-ready prompt for a coding agent.'
    case 'claude':
      return isZh
        ? '把口述需求整理成更适合长上下文分析与写作的提示词。'
        : 'Rewrite speech into a clearer long-context prompt for analysis or writing.'
    case 'structured':
      return isZh
        ? '把口述整理成通用的 AI 结构化 brief。'
        : 'Rewrite speech into a general structured AI brief.'
    case 'direct':
    default:
      return isZh
        ? '像输入法一样，直接输出整理后的文字。'
        : 'Behave like a polished dictation input mode.'
  }
}

export function getPromptRoleLabel(role: PromptRole | string | null | undefined, isZh: boolean) {
  const option = PROMPT_ROLE_OPTIONS.find((item) => item.value === role)
  if (!option) {
    return isZh ? '通用' : 'General'
  }
  return isZh ? option.zhLabel : option.label
}

export function getPromptRoleDescription(
  role: PromptRole | string | null | undefined,
  isZh: boolean,
) {
  const option = PROMPT_ROLE_OPTIONS.find((item) => item.value === role)
  if (!option) {
    return isZh
      ? '保持通用型 Prompt，不额外加入特定角色视角。'
      : 'Keep the prompt broadly useful without adding a role-specific lens.'
  }
  return isZh ? option.zhDescription : option.description
}
