import {
  QUICK_EXAMPLES,
  buildSpokenReply,
  describePermission,
  type MessageRole,
  type MessageTone,
  useChildPromptConversation,
} from './useChildPromptConversation'

export function ChildVoiceExperiment() {
  const childChat = useChildPromptConversation()
  const {
    activeFollowUp,
    composerPlaceholder,
    conversation,
    copyState,
    draftText,
    generatedPrompt,
    handleComposerKeyDown,
    handleContinueAfterPrompt,
    handleCopyPrompt,
    handleNewSession,
    handleSendText,
    handleStartListening,
    handleStopListening,
    isSpeakingReply,
    lastChildResponse,
    loading,
    messagesRef,
    promptExpanded,
    recorder,
    result,
    setDraftText,
    setPromptExpanded,
    speakReply,
    stopReplyPlayback,
    visibleError,
    visibleStatus,
    workingStatus,
  } = childChat

  return (
    <div className="mx-auto flex h-full min-h-0 w-full max-w-5xl flex-col bg-[#edf3fb] p-4 text-[#111827]">
      <div className="flex h-full min-h-0 flex-col overflow-hidden rounded-[28px] border border-[#cbd5e1] bg-[#f8fbff] shadow-[0_20px_60px_rgba(15,23,42,0.12)]">
        <header className="border-b border-[#d8e2ef] bg-white px-6 py-5">
          <div className="flex items-center justify-between gap-4">
            <div className="space-y-1">
              <div className="text-xs font-semibold uppercase tracking-[0.24em] text-[#64748b]">
                Child Prompt Builder
              </div>
              <h1 className="text-[26px] font-bold text-[#0f172a]">
                先聊清楚，再生成给 AI 的任务
              </h1>
              <p className="text-sm text-[#475569]">
                我会少问几个关键问题，信息够了就整理成可以复制的 prompt。
              </p>
            </div>

            <div className="flex items-center gap-2">
              <StatusPill label={visibleStatus} />
              {lastChildResponse ? (
                <button
                  type="button"
                  onClick={() =>
                    isSpeakingReply
                      ? stopReplyPlayback()
                      : void speakReply(
                          buildSpokenReply(lastChildResponse, activeFollowUp)
                        )
                  }
                  className="rounded-full border border-[#cbd5e1] bg-white px-4 py-2 text-sm font-medium text-[#0f172a] transition-colors hover:bg-[#f1f5f9]"
                >
                  {isSpeakingReply ? '停止朗读' : '再读一遍'}
                </button>
              ) : null}
              <button
                type="button"
                onClick={handleNewSession}
                className="rounded-full border border-[#cbd5e1] bg-white px-4 py-2 text-sm font-medium text-[#0f172a] transition-colors hover:bg-[#f1f5f9]"
              >
                新对话
              </button>
            </div>
          </div>
        </header>

        <div
          ref={messagesRef}
          className="flex-1 overflow-y-auto bg-[#f3f7fc] px-5 py-5"
        >
          <div className="mx-auto flex w-full max-w-4xl flex-col gap-4">
            {conversation.map((item) => (
              <ChatBubble
                key={item.id}
                role={item.role}
                text={item.text}
                tone={item.tone}
              />
            ))}

            {loading && !isSpeakingReply ? (
              <CenteredActivity label={workingStatus} />
            ) : null}

            {isSpeakingReply ? (
              <CenteredActivity label="正在朗读" mode="speaking" />
            ) : null}
          </div>
        </div>

        <footer className="border-t border-[#d8e2ef] bg-white px-5 py-4">
          <div className="mx-auto w-full max-w-4xl">
            <div className="mb-3 flex flex-wrap gap-2">
              {QUICK_EXAMPLES.map((preset) => (
                <button
                  key={preset.label}
                  type="button"
                  onClick={() => setDraftText(preset.text)}
                  className="rounded-full border border-[#d2dbe8] bg-[#f8fafc] px-3 py-1.5 text-xs font-medium text-[#334155] transition-colors hover:bg-[#eaf1fb]"
                >
                  {preset.label}
                </button>
              ))}
            </div>

            {generatedPrompt ? (
              <PromptReadyPanel
                title={result?.child_response?.prompt_title ?? 'AI 编程任务'}
                prompt={generatedPrompt}
                expanded={promptExpanded}
                copyState={copyState}
                onCopy={() => void handleCopyPrompt()}
                onToggle={() => setPromptExpanded((value) => !value)}
                onContinue={handleContinueAfterPrompt}
              />
            ) : null}

            <div className="rounded-[26px] border border-[#cfd9ea] bg-[#f8fbff] p-3 shadow-[inset_0_1px_0_rgba(255,255,255,0.7)]">
              <textarea
                value={draftText}
                onChange={(event) => setDraftText(event.target.value)}
                onKeyDown={handleComposerKeyDown}
                placeholder={composerPlaceholder}
                rows={4}
                className="min-h-[112px] w-full resize-none border-0 bg-transparent text-[16px] leading-7 text-[#0f172a] outline-none placeholder:text-[#94a3b8]"
              />

              <div className="mt-3 flex flex-wrap items-center justify-between gap-3 border-t border-[#e2e8f0] pt-3">
                <div className="space-y-1 text-xs text-[#64748b]">
                  <div>F9 说话 · Enter 发送 · Shift+Enter 换行</div>
                  <div>
                    麦克风：{describePermission(recorder.permissionState)} · 音量：
                    {Math.round(recorder.volumeLevel * 100)}%
                  </div>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() =>
                      recorder.listening
                        ? void handleStopListening()
                        : void handleStartListening()
                    }
                    disabled={loading || recorder.loading}
                    className={`rounded-full px-5 py-2.5 text-sm font-semibold transition-colors ${
                      loading || recorder.loading
                        ? 'cursor-not-allowed bg-[#cbd5e1] text-white'
                        : recorder.listening
                          ? 'bg-[#f59e0b] text-white hover:bg-[#d97706]'
                          : 'bg-[#2563eb] text-white hover:bg-[#1d4ed8]'
                    }`}
                  >
                    {recorder.listening ? '结束说话（F9）' : '按 F9 说话'}
                  </button>

                  <button
                    type="button"
                    onClick={() => void handleSendText()}
                    disabled={loading || !draftText.trim()}
                    className={`rounded-full px-5 py-2.5 text-sm font-semibold transition-colors ${
                      loading || !draftText.trim()
                        ? 'cursor-not-allowed bg-[#d7dee8] text-[#94a3b8]'
                        : 'bg-[#0f172a] text-white hover:bg-[#1e293b]'
                    }`}
                  >
                    发送
                  </button>
                </div>
              </div>
            </div>

            {visibleError ? (
              <div className="mt-3 rounded-2xl border border-[#ef4444] bg-[#fff1f2] px-4 py-3 text-sm text-[#b91c1c]">
                {visibleError}
              </div>
            ) : null}
          </div>
        </footer>
      </div>
    </div>
  )
}

function ChatBubble({
  role,
  text,
  tone = 'normal',
}: {
  role: MessageRole
  text: string
  tone?: MessageTone
}) {
  const isChild = role === 'child'
  const bubbleClass = isChild
    ? 'border-[#bfdbfe] bg-[#dbeafe] text-[#0f172a]'
    : tone === 'error'
      ? 'border-[#fecaca] bg-[#fff1f2] text-[#b91c1c]'
      : tone === 'success'
        ? 'border-[#bbf7d0] bg-[#f0fdf4] text-[#14532d]'
        : 'border-[#d5deeb] bg-white text-[#0f172a]'

  return (
    <div className={`flex ${isChild ? 'justify-end' : 'justify-start'}`}>
      <div
        className={`max-w-[82%] whitespace-pre-wrap rounded-[24px] border px-4 py-3 text-[15px] leading-7 shadow-sm ${bubbleClass}`}
      >
        <div className="mb-1 text-[11px] font-semibold uppercase tracking-[0.12em] text-[#64748b]">
          {isChild ? '孩子' : 'AI'}
        </div>
        <div>{text}</div>
      </div>
    </div>
  )
}

function CenteredActivity({
  label,
  mode = 'thinking',
}: {
  label: string
  mode?: 'thinking' | 'speaking'
}) {
  return (
    <div className="flex justify-center py-2">
      <div className="flex items-center gap-3 rounded-full border border-[#cbd5e1] bg-white px-5 py-3 text-sm font-medium text-[#334155] shadow-sm">
        {mode === 'speaking' ? (
          <span className="relative inline-flex h-5 w-5 items-center justify-center">
            <span className="absolute h-5 w-5 animate-ping rounded-full bg-[#22c55e] opacity-25" />
            <span className="h-2.5 w-2.5 rounded-full bg-[#16a34a]" />
          </span>
        ) : (
          <span className="flex items-center gap-2">
            <span className="h-4 w-4 animate-spin rounded-full border-2 border-[#2563eb] border-t-transparent" />
            <span className="flex items-center gap-1">
              <span className="h-2 w-2 animate-bounce rounded-full bg-[#2563eb]" />
              <span
                className="h-2 w-2 animate-bounce rounded-full bg-[#2563eb]"
                style={{ animationDelay: '120ms' }}
              />
              <span
                className="h-2 w-2 animate-bounce rounded-full bg-[#2563eb]"
                style={{ animationDelay: '240ms' }}
              />
            </span>
          </span>
        )}
        <span>{label}</span>
      </div>
    </div>
  )
}

function PromptReadyPanel({
  title,
  prompt,
  expanded,
  copyState,
  onCopy,
  onToggle,
  onContinue,
}: {
  title: string
  prompt: string
  expanded: boolean
  copyState: 'idle' | 'copied' | 'failed'
  onCopy: () => void
  onToggle: () => void
  onContinue: () => void
}) {
  return (
    <div className="mb-3 rounded-[22px] border border-[#86efac] bg-[#f0fdf4] p-4 text-[#14532d]">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <div className="text-sm font-bold">准备好了</div>
          <div className="mt-1 text-sm text-[#166534]">{title}</div>
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={onCopy}
            className="rounded-full bg-[#16a34a] px-4 py-2 text-sm font-semibold text-white hover:bg-[#15803d]"
          >
            {copyState === 'copied'
              ? '已复制'
              : copyState === 'failed'
                ? '复制失败'
                : '复制 prompt'}
          </button>
          <button
            type="button"
            onClick={onToggle}
            className="rounded-full border border-[#86efac] bg-white px-4 py-2 text-sm font-semibold text-[#14532d] hover:bg-[#dcfce7]"
          >
            {expanded ? '收起' : '展开查看'}
          </button>
          <button
            type="button"
            onClick={onContinue}
            className="rounded-full border border-[#86efac] bg-white px-4 py-2 text-sm font-semibold text-[#14532d] hover:bg-[#dcfce7]"
          >
            继续补充
          </button>
        </div>
      </div>

      {expanded ? (
        <pre className="mt-4 max-h-56 overflow-auto whitespace-pre-wrap rounded-2xl border border-[#bbf7d0] bg-white p-4 text-xs leading-6 text-[#0f172a]">
          {prompt}
        </pre>
      ) : null}
    </div>
  )
}

function StatusPill({ label }: { label: string }) {
  return (
    <span className="inline-flex rounded-full border border-[#d5deeb] bg-[#f8fafc] px-3 py-1 text-xs font-medium text-[#475569]">
      {label}
    </span>
  )
}
