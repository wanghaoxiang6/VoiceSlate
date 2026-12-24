import type { ConversationItem } from '../Experiments/ChildVoice/useChildPromptConversation'

export function PetSpeechBubble({
  latestAiMessage,
  loading,
  speaking,
  status,
  promptReady,
  promptTitle,
  prompt,
  promptExpanded,
  copyState,
  compact = false,
  onCopyPrompt,
  onTogglePrompt,
  onContinue,
}: {
  latestAiMessage: ConversationItem | null
  loading: boolean
  speaking: boolean
  status: string
  promptReady: boolean
  promptTitle?: string
  prompt?: string | null
  promptExpanded: boolean
  copyState: 'idle' | 'copied' | 'failed'
  compact?: boolean
  onCopyPrompt: () => void
  onTogglePrompt: () => void
  onContinue: () => void
}) {
  if (loading && !speaking) {
    return <FloatingStatus label={status} mode="thinking" />
  }

  if (speaking) {
    return <FloatingStatus label="正在朗读" mode="speaking" />
  }

  const text =
    latestAiMessage?.text ||
    '我在听。下一步：点我或按 F9，说一个你想做的小程序。'

  return (
    <div className="pointer-events-auto relative max-w-[320px] rounded-[28px] border border-[#d8e3ef] bg-[#fffdf6] p-4 text-[#102033]">
      <span className="absolute -left-3 bottom-8 h-6 w-6 rotate-45 border-b border-l border-[#d8e3ef] bg-[#fffdf6]" />
      <div className="mb-2 flex items-center gap-2">
        <span className="h-2.5 w-2.5 rounded-full bg-[#2f7df6]" />
        <span className="text-[12px] font-black uppercase tracking-[0.18em] text-[#58708c]">
          Pet AI
        </span>
      </div>

      <div
        className={`relative whitespace-pre-wrap font-semibold ${
          compact ? 'text-[14px] leading-6' : 'text-[15px] leading-7'
        }`}
      >
        {promptReady
          ? '准备好了，我整理成了一个可以给 AI 的任务。'
          : text}
      </div>

      {promptReady && prompt ? (
        <div className="mt-3 rounded-[20px] border border-[#b8ebc6] bg-[#f1fff4] p-3">
          <div className="text-[13px] font-black text-[#14532d]">
            {promptTitle || 'AI 编程任务'}
          </div>
          <div className="mt-2 flex flex-wrap gap-2">
            <button
              type="button"
              onClick={onCopyPrompt}
              className="rounded-full bg-[#16a34a] px-3 py-1.5 text-[12px] font-black text-white hover:bg-[#15803d]"
            >
              {copyState === 'copied'
                ? '已复制'
                : copyState === 'failed'
                  ? '复制失败'
                  : '复制 prompt'}
            </button>
            <button
              type="button"
              onClick={onTogglePrompt}
              className="rounded-full border border-[#98d9aa] bg-white px-3 py-1.5 text-[12px] font-black text-[#14532d] hover:bg-[#dcfce7]"
            >
              {promptExpanded ? '收起' : '展开'}
            </button>
            <button
              type="button"
              onClick={onContinue}
              className="rounded-full border border-[#98d9aa] bg-white px-3 py-1.5 text-[12px] font-black text-[#14532d] hover:bg-[#dcfce7]"
            >
              继续补充
            </button>
          </div>
          {promptExpanded ? (
            <pre className="mt-3 max-h-28 overflow-auto whitespace-pre-wrap rounded-[16px] bg-white p-3 text-[11px] leading-5 text-[#0f172a]">
              {prompt}
            </pre>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}

function FloatingStatus({
  label,
  mode,
}: {
  label: string
  mode: 'thinking' | 'speaking'
}) {
  return (
    <div className="pointer-events-none flex min-w-[210px] justify-center rounded-full border border-[#d8e3ef] bg-white px-5 py-3 text-[13px] font-black text-[#19324a]">
      <span className="mr-3 inline-flex items-center gap-1.5">
        {mode === 'speaking' ? (
          <>
            <span className="h-2 w-2 animate-pulse rounded-full bg-[#16a34a]" />
            <span className="h-3 w-2 animate-pulse rounded-full bg-[#16a34a]" />
            <span className="h-4 w-2 animate-pulse rounded-full bg-[#16a34a]" />
          </>
        ) : (
          <>
            <span className="h-2.5 w-2.5 animate-bounce rounded-full bg-[#2f7df6]" />
            <span
              className="h-2.5 w-2.5 animate-bounce rounded-full bg-[#2f7df6]"
              style={{ animationDelay: '120ms' }}
            />
            <span
              className="h-2.5 w-2.5 animate-bounce rounded-full bg-[#2f7df6]"
              style={{ animationDelay: '240ms' }}
            />
          </>
        )}
      </span>
      {label}
    </div>
  )
}
