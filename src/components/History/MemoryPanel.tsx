import { Brain, BookUser, ClipboardList, Plus, RefreshCcw, Trash2 } from 'lucide-react'
import type { MemoryCenter, MemoryEntryCard, MemoryType } from '../../stores/appStore'

interface MemoryPanelProps {
  isZh: boolean
  memoryCenter: MemoryCenter | null
  loading: boolean
  error: string | null
  draftSummary: string
  draftType: MemoryType
  saving: boolean
  onDraftSummaryChange: (value: string) => void
  onDraftTypeChange: (value: MemoryType) => void
  onToggleMemory: (card: MemoryEntryCard) => void
  onDeleteMemory: (card: MemoryEntryCard) => void
  onAddMemory: () => void
  onRebuild: () => void
}

export function MemoryPanel({
  isZh,
  memoryCenter,
  loading,
  error,
  draftSummary,
  draftType,
  saving,
  onDraftSummaryChange,
  onDraftTypeChange,
  onToggleMemory,
  onDeleteMemory,
  onAddMemory,
  onRebuild,
}: MemoryPanelProps) {
  const diagnostics = memoryCenter?.diagnostics

  return (
    <div className="space-y-4">
      <div className="grid gap-4 xl:grid-cols-[1.25fr_0.95fr]">
        <section className="jelly-card ui-bubble-card rounded-[22px] border border-border bg-bg-primary/75 p-5 shadow-[0_28px_80px_rgba(14,20,26,0.06)]">
          <div className="flex items-start justify-between gap-4">
            <div className="space-y-1">
              <div className="inline-flex items-center gap-2 rounded-full border border-border bg-bg-secondary/70 px-3 py-1 text-[11px] uppercase tracking-[0.24em] text-text-tertiary">
                <Brain size={12} />
                {isZh ? '学习档案' : 'Learning profile'}
              </div>
              <h3 className="text-[18px] font-semibold text-text-primary">
                {isZh ? '越来越懂你，但保持可控' : 'Learns you, stays controllable'}
              </h3>
              <p className="text-[12px] leading-relaxed text-text-secondary">
                {isZh
                  ? '这里展示 VoiceSlate 从本地历史中学到的长期偏好、工作主题和项目决策。不会直接篡改原始语音，只在 Prompt / 问答 / 翻译优化里按相关性调用。'
                  : 'This shows what VoiceSlate has learned from your local history. It does not rewrite raw dictation directly; it only assists prompt, ask, and translation flows when relevant.'}
              </p>
            </div>
            <button
              onClick={onRebuild}
              disabled={loading}
              className="inline-flex items-center gap-2 rounded-full border border-border bg-bg-secondary/70 px-4 py-2 text-[12px] text-text-primary transition hover:bg-bg-secondary disabled:opacity-60"
            >
              <RefreshCcw size={13} className={loading ? 'animate-spin' : ''} />
              {loading ? (isZh ? '分析中...' : 'Rebuilding...') : isZh ? '重新学习' : 'Rebuild'}
            </button>
          </div>

          {error && (
            <div className="mt-4 rounded-[16px] border border-red-400/20 bg-red-500/5 px-4 py-3 text-[12px] text-red-500">
              {error}
            </div>
          )}

          <div className="mt-5 grid gap-3 md:grid-cols-2">
            <ProfileMetric
              label={isZh ? '语料条数' : 'Entries'}
              value={String(memoryCenter?.profile.total_entries ?? 0)}
            />
            <ProfileMetric
              label={isZh ? '平均口速' : 'Average pace'}
              value={`${Math.round(memoryCenter?.profile.average_chars_per_minute ?? 0)} ${isZh ? '字/分钟' : 'chars/min'}`}
            />
            <ProfileMetric
              label={isZh ? '最近一周口速' : 'Recent pace'}
              value={`${Math.round(memoryCenter?.profile.recent_chars_per_minute ?? 0)} ${isZh ? '字/分钟' : 'chars/min'}`}
            />
            <ProfileMetric
              label={isZh ? '长期记忆数' : 'Memories'}
              value={String(diagnostics?.total_items ?? 0)}
            />
          </div>

          <div className="mt-5 grid gap-3 lg:grid-cols-2">
            <TagCard
              title={isZh ? '常见工作主题' : 'Focus themes'}
              items={
                memoryCenter?.profile.focus_themes.map((item) => `${item.label} · ${item.score}`) ??
                []
              }
              emptyLabel={isZh ? '还在学习中' : 'Still learning'}
            />
            <TagCard
              title={isZh ? '表达偏好' : 'Expression preferences'}
              items={
                memoryCenter?.profile.expression_preferences.map(
                  (item) => `${item.label} · ${item.score}`,
                ) ?? []
              }
              emptyLabel={isZh ? '还没有稳定偏好' : 'No stable preference yet'}
            />
            <TagCard
              title={isZh ? '行业/领域术语' : 'Domain terms'}
              items={
                memoryCenter?.profile.domain_terms.map((item) => `${item.term} · ${item.count}`) ??
                []
              }
              emptyLabel={isZh ? '术语还不够多' : 'Not enough terms yet'}
            />
            <TagCard
              title={isZh ? '推荐加入个人词典' : 'Suggested dictionary terms'}
              items={
                memoryCenter?.profile.suggested_dictionary_terms.map(
                  (item) => `${item.term} · ${item.count}`,
                ) ?? []
              }
              emptyLabel={isZh ? '暂时没有推荐' : 'No suggestion yet'}
            />
          </div>
        </section>

        <section className="jelly-card ui-bubble-card rounded-[22px] border border-border bg-[linear-gradient(180deg,rgba(255,255,255,0.82),rgba(248,250,252,0.94))] p-5 shadow-[0_28px_80px_rgba(14,20,26,0.05)] dark:bg-[linear-gradient(180deg,rgba(18,24,32,0.88),rgba(15,19,27,0.94))]">
          <div className="inline-flex items-center gap-2 rounded-full border border-border bg-bg-secondary/65 px-3 py-1 text-[11px] uppercase tracking-[0.24em] text-text-tertiary">
            <BookUser size={12} />
            {isZh ? '诊断与记忆控制' : 'Diagnostics & controls'}
          </div>

          <div className="mt-4 space-y-3">
            <DiagnosticRow
              label={isZh ? '记忆后端' : 'Backend'}
              value={diagnostics?.backend ?? 'local_profile'}
            />
            <DiagnosticRow
              label={isZh ? '最近一次 AI 总结' : 'Last AI summary'}
              value={diagnostics?.last_ai_summary_status || (isZh ? '未运行' : 'Not run')}
            />
            <DiagnosticRow
              label={isZh ? '最近一次截图' : 'Last screenshot'}
              value={diagnostics?.last_screenshot_status || (isZh ? '未记录' : 'Not recorded')}
            />
            <DiagnosticRow
              label={isZh ? '最近更新时间' : 'Last updated'}
              value={memoryCenter?.last_updated_at || '—'}
            />
            {diagnostics?.last_ai_summary_error && (
              <div className="rounded-[14px] border border-amber-400/20 bg-amber-500/5 px-3 py-3 text-[12px] text-amber-600">
                {diagnostics.last_ai_summary_error}
              </div>
            )}
          </div>

          <div className="jelly-card ui-bubble-card-subtle mt-6 rounded-[18px] border border-border bg-bg-secondary/50 p-4">
            <div className="flex items-center gap-2 text-[13px] font-medium text-text-primary">
              <ClipboardList size={14} />
              {isZh ? '手动补充记忆' : 'Add a manual memory'}
            </div>
            <p className="mt-1 text-[12px] text-text-secondary">
              {isZh
                ? '适合补充非常明确、你希望长期保留的项目偏好或个人习惯。'
                : 'Add a durable preference or project decision you want the product to remember.'}
            </p>

            <div className="mt-3 flex flex-wrap gap-2">
              {(['personal', 'project'] as MemoryType[]).map((type) => (
                <button
                  key={type}
                  onClick={() => onDraftTypeChange(type)}
                  className={`rounded-full px-3 py-1.5 text-[12px] transition ${
                    draftType === type
                      ? 'bg-accent text-white'
                      : 'border border-border bg-bg-primary text-text-secondary hover:text-text-primary'
                  }`}
                >
                  {type === 'project'
                    ? isZh
                      ? '项目记忆'
                      : 'Project'
                    : isZh
                      ? '个人记忆'
                      : 'Personal'}
                </button>
              ))}
            </div>

            <textarea
              value={draftSummary}
              onChange={(event) => onDraftSummaryChange(event.target.value)}
              placeholder={
                isZh
                  ? '例如：优先 GitHub 开源方案；截图默认进剪贴板；Prompt 先按产品经理视角整理。'
                  : 'For example: prefer GitHub OSS first, screenshot defaults to clipboard, prompts should start with a product-manager framing.'
              }
              className="ui-input-focus mt-3 min-h-[108px] w-full rounded-[16px] border border-border bg-bg-primary px-3 py-3 text-[13px] text-text-primary outline-none"
            />
            <button
              onClick={onAddMemory}
              disabled={saving || !draftSummary.trim()}
              className="mt-3 inline-flex items-center gap-2 rounded-full bg-accent px-4 py-2 text-[12px] font-medium text-white transition hover:opacity-90 disabled:opacity-60"
            >
              <Plus size={13} />
              {saving ? (isZh ? '保存中...' : 'Saving...') : isZh ? '保存记忆' : 'Save memory'}
            </button>
          </div>
        </section>
      </div>

      <div className="grid gap-4 xl:grid-cols-2">
        <MemoryListCard
          title={isZh ? '最近学到的个人偏好' : 'Recent personal memories'}
          items={memoryCenter?.recent_memories ?? []}
          emptyLabel={isZh ? '还没有形成稳定的个人记忆。' : 'No stable personal memory yet.'}
          isZh={isZh}
          onToggleMemory={onToggleMemory}
          onDeleteMemory={onDeleteMemory}
        />
        <MemoryListCard
          title={isZh ? '项目决策记忆' : 'Project decision memories'}
          items={memoryCenter?.project_memories ?? []}
          emptyLabel={isZh ? '还没有提炼出明确的项目决策。' : 'No explicit project memory yet.'}
          isZh={isZh}
          onToggleMemory={onToggleMemory}
          onDeleteMemory={onDeleteMemory}
        />
      </div>
    </div>
  )
}

function ProfileMetric({ label, value }: { label: string; value: string }) {
  return (
    <div className="jelly-card ui-bubble-card-subtle rounded-[18px] border border-border bg-bg-secondary/55 px-4 py-3">
      <p className="text-[11px] uppercase tracking-[0.24em] text-text-tertiary">{label}</p>
      <p className="mt-2 text-[20px] font-semibold text-text-primary">{value}</p>
    </div>
  )
}

function TagCard({
  title,
  items,
  emptyLabel,
}: {
  title: string
  items: string[]
  emptyLabel: string
}) {
  return (
    <div className="jelly-card ui-bubble-card-subtle rounded-[18px] border border-border bg-bg-secondary/55 p-4">
      <p className="text-[13px] font-medium text-text-primary">{title}</p>
      <div className="mt-3 flex flex-wrap gap-2">
        {items.length === 0 ? (
          <p className="text-[12px] text-text-tertiary">{emptyLabel}</p>
        ) : (
          items.map((item) => (
            <span
              key={item}
              className="rounded-full border border-border bg-bg-primary px-3 py-1.5 text-[12px] text-text-secondary"
            >
              {item}
            </span>
          ))
        )}
      </div>
    </div>
  )
}

function DiagnosticRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-center justify-between gap-3 rounded-[14px] border border-border bg-bg-secondary/50 px-3 py-2">
      <span className="text-[12px] text-text-secondary">{label}</span>
      <span className="text-[12px] font-medium text-text-primary">{value}</span>
    </div>
  )
}

function MemoryListCard({
  title,
  items,
  emptyLabel,
  isZh,
  onToggleMemory,
  onDeleteMemory,
}: {
  title: string
  items: MemoryEntryCard[]
  emptyLabel: string
  isZh: boolean
  onToggleMemory: (card: MemoryEntryCard) => void
  onDeleteMemory: (card: MemoryEntryCard) => void
}) {
  return (
    <section className="jelly-card ui-bubble-card rounded-[22px] border border-border bg-bg-primary/75 p-5 shadow-[0_28px_80px_rgba(14,20,26,0.04)]">
      <h3 className="text-[15px] font-semibold text-text-primary">{title}</h3>
      <div className="mt-4 space-y-3">
        {items.length === 0 ? (
          <p className="rounded-[16px] border border-border bg-bg-secondary/55 px-4 py-4 text-[12px] text-text-tertiary">
            {emptyLabel}
          </p>
        ) : (
          items.map((card) => (
            <article
              key={card.id}
              className="jelly-card ui-bubble-card-subtle rounded-[18px] border border-border bg-bg-secondary/55 p-4"
            >
              <div className="flex items-start justify-between gap-3">
                <div className="space-y-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="rounded-full border border-border bg-bg-primary px-2.5 py-1 text-[11px] text-text-secondary">
                      {card.origin}
                    </span>
                    <span className="rounded-full border border-border bg-bg-primary px-2.5 py-1 text-[11px] text-text-secondary">
                      {Math.round(card.confidence * 100)}%
                    </span>
                    {!card.enabled && (
                      <span className="rounded-full border border-amber-300/30 bg-amber-500/10 px-2.5 py-1 text-[11px] text-amber-600">
                        {isZh ? '已停用' : 'Disabled'}
                      </span>
                    )}
                  </div>
                  <p className="text-[13px] leading-relaxed text-text-primary">{card.summary}</p>
                  <div className="flex flex-wrap gap-2">
                    {card.tags.map((tag) => (
                      <span
                        key={`${card.id}-${tag}`}
                        className="rounded-full bg-bg-primary px-2.5 py-1 text-[11px] text-text-secondary"
                      >
                        {tag}
                      </span>
                    ))}
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    onClick={() => onToggleMemory(card)}
                    className={`rounded-full px-3 py-1.5 text-[11px] transition ${
                      card.enabled
                        ? 'border border-border bg-bg-primary text-text-secondary hover:text-text-primary'
                        : 'bg-accent text-white'
                    }`}
                  >
                    {card.enabled ? (isZh ? '停用' : 'Disable') : isZh ? '启用' : 'Enable'}
                  </button>
                  <button
                    onClick={() => onDeleteMemory(card)}
                    className="inline-flex items-center gap-1 rounded-full border border-border bg-bg-primary px-3 py-1.5 text-[11px] text-text-secondary transition hover:text-red-500"
                  >
                    <Trash2 size={11} />
                    {isZh ? '删除' : 'Delete'}
                  </button>
                </div>
              </div>
            </article>
          ))
        )}
      </div>
    </section>
  )
}
