import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type PointerEvent,
} from 'react'

import { PetPicker } from './PetPicker'
import { PetSpeechBubble } from './PetSpeechBubble'
import { PetSprite } from './PetSprite'
import {
  CHILD_PET_STORAGE_KEY,
  findChildPet,
  type ChildPetConfig,
  type PetAnimationState,
} from './petCatalog'
import { useChildPromptConversation } from '../Experiments/ChildVoice/useChildPromptConversation'

const DRAG_THRESHOLD = 6

export function ChildPetApp() {
  const [selectedPet, setSelectedPet] = useState(() =>
    findChildPet(localStorage.getItem(CHILD_PET_STORAGE_KEY))
  )
  const [pickerOpen, setPickerOpen] = useState(false)
  const [petMenuOpen, setPetMenuOpen] = useState(false)
  const dragStart = useRef<{ x: number; y: number } | null>(null)
  const isDragging = useRef(false)

  const childChat = useChildPromptConversation()
  const {
    conversation,
    copyState,
    generatedPrompt,
    handleContinueAfterPrompt,
    handleCopyPrompt,
    handleNewSession,
    handleStartListening,
    handleStopListening,
    isSpeakingReply,
    loading,
    promptExpanded,
    recorder,
    result,
    setPromptExpanded,
    slotPhase,
    visibleError,
    visibleStatus,
    workingStatus,
  } = childChat

  useEffect(() => {
    const htmlBackground = document.documentElement.style.background
    const bodyBackground = document.body.style.background
    document.documentElement.style.background = 'transparent'
    document.body.style.background = 'transparent'

    import('@tauri-apps/api/window')
      .then(async ({ getCurrentWindow, LogicalSize }) => {
        await getCurrentWindow().setSize(new LogicalSize(540, 380)).catch(() => {})
      })
      .catch(() => {})

    return () => {
      document.documentElement.style.background = htmlBackground
      document.body.style.background = bodyBackground
    }
  }, [])

  const latestAiMessage = useMemo(
    () => {
      const childHasSpoken = conversation.some((message) => message.role === 'child')
      if (!childHasSpoken) return null

      return (
        [...conversation]
          .reverse()
          .find((message) => message.role === 'ai' && message.tone !== 'error') ??
        null
      )
    },
    [conversation]
  )

  const petState = getPetState(slotPhase, recorder.listening, visibleError)

  function handleSelectPet(pet: ChildPetConfig) {
    setSelectedPet(pet)
    localStorage.setItem(CHILD_PET_STORAGE_KEY, pet.slug)
  }

  function handleToggleListening() {
    if (loading || recorder.loading) return

    if (recorder.listening) {
      void handleStopListening()
    } else {
      void handleStartListening()
    }
  }

  function handlePointerDown(event: PointerEvent) {
    if (event.button !== 0) return
    dragStart.current = { x: event.clientX, y: event.clientY }
    isDragging.current = false
  }

  function handlePointerMove(event: PointerEvent) {
    if (!dragStart.current || isDragging.current) return

    const dx = event.clientX - dragStart.current.x
    const dy = event.clientY - dragStart.current.y
    if (Math.abs(dx) <= DRAG_THRESHOLD && Math.abs(dy) <= DRAG_THRESHOLD) return

    isDragging.current = true
    dragStart.current = null
    import('@tauri-apps/api/window')
      .then(({ getCurrentWindow }) =>
        getCurrentWindow()
          .startDragging()
          .catch(() => {})
      )
      .catch(() => {})
  }

  function handlePointerUp(event: PointerEvent) {
    if (event.button !== 0) return

    if (isDragging.current) {
      isDragging.current = false
      dragStart.current = null
      return
    }

    dragStart.current = null
    handleToggleListening()
  }

  function handleContextMenu(event: MouseEvent) {
    event.preventDefault()
    setPetMenuOpen((value) => !value)
  }

  async function openFullChat() {
    try {
      const { WebviewWindow } = await import('@tauri-apps/api/webviewWindow')
      const mainWindow = await WebviewWindow.getByLabel('main')
      await mainWindow?.emit('navigate', '#/experiments/child-slot')
      await mainWindow?.show()
      await mainWindow?.setFocus()
    } catch {
      window.location.hash = '#/experiments/child-slot'
    }
  }

  return (
    <div className="relative h-screen w-screen overflow-hidden bg-transparent text-[#102033]">
      <main className="relative flex h-full w-full items-end justify-center px-3 pb-5">
        <div className="pointer-events-none relative h-[320px] w-[500px] overflow-visible">
          <div className="pointer-events-auto absolute bottom-0 left-5 flex flex-col items-center">
            {recorder.listening ? (
              <div className="pointer-events-none absolute top-12 z-0 h-[150px] w-[150px] animate-pulse rounded-full border-4 border-[#2f7df6]/80 bg-[#dbeafe]/35 shadow-[0_0_22px_rgba(47,125,246,0.55)]" />
            ) : null}
            <PetSprite
              pet={selectedPet}
              state={petState}
              onInteract={handleToggleListening}
              onContextMenu={handleContextMenu}
              onDragStart={handlePointerDown}
              onDragMove={handlePointerMove}
              onDragEnd={handlePointerUp}
            />
            <div
              className={`pointer-events-auto -mt-3 rounded-full border px-3 py-1 text-[11px] font-black ${
                recorder.listening
                  ? 'border-[#2f7df6] bg-[#2f7df6] text-white'
                  : 'border-[#d8e3ef] bg-white text-[#40566f]'
              }`}
            >
              {recorder.listening ? '正在听你说' : '点我 / F9 说话'}
            </div>
          </div>

          <div className="pointer-events-auto absolute bottom-[96px] left-[188px]">
            <PetSpeechBubble
              latestAiMessage={latestAiMessage}
              loading={loading}
              speaking={isSpeakingReply}
              status={loading ? workingStatus : visibleStatus}
              promptReady={Boolean(generatedPrompt && slotPhase === 'prompt_ready')}
              promptTitle={result?.child_response?.prompt_title ?? undefined}
              prompt={generatedPrompt}
              promptExpanded={promptExpanded}
              copyState={copyState}
              compact
              onCopyPrompt={() => void handleCopyPrompt()}
              onTogglePrompt={() => setPromptExpanded((value) => !value)}
              onContinue={handleContinueAfterPrompt}
            />
          </div>

          <button
            type="button"
            onClick={() => setPetMenuOpen((value) => !value)}
            className="pointer-events-auto absolute bottom-9 left-[154px] h-9 w-9 rounded-full border border-[#d8e3ef] bg-white text-[18px] font-black text-[#40566f] hover:bg-[#eef5ff]"
            title="菜单"
          >
            ⋯
          </button>

          {petMenuOpen ? (
            <div className="pointer-events-auto absolute bottom-20 left-[104px] flex flex-col gap-2 rounded-[20px] border border-[#d8e3ef] bg-white p-2 text-[12px] font-black text-[#334155]">
              <button
                type="button"
                onClick={() => {
                  setPickerOpen(true)
                  setPetMenuOpen(false)
                }}
                className="rounded-full px-4 py-2 text-left hover:bg-[#eef5ff]"
              >
                换宠物
              </button>
              <button
                type="button"
                onClick={() => void openFullChat()}
                className="rounded-full px-4 py-2 text-left hover:bg-[#eef5ff]"
              >
                完整页
              </button>
              <button
                type="button"
                onClick={() => {
                  handleNewSession()
                  setPetMenuOpen(false)
                }}
                className="rounded-full px-4 py-2 text-left hover:bg-[#eef5ff]"
              >
                新对话
              </button>
            </div>
          ) : null}
        </div>
      </main>

      {visibleError ? (
        <div className="pointer-events-auto absolute left-5 right-5 top-4 rounded-[18px] border border-[#fecaca] bg-[#fff1f2] px-4 py-3 text-[13px] font-bold text-[#b91c1c]">
          {visibleError}
        </div>
      ) : null}

      {pickerOpen ? (
        <PetPicker
          selectedSlug={selectedPet.slug}
          onSelect={handleSelectPet}
          onClose={() => setPickerOpen(false)}
        />
      ) : null}
    </div>
  )
}

function getPetState(
  phase: string,
  listening: boolean,
  error?: string | null
): PetAnimationState {
  if (error) return 'failed'
  if (listening) return 'wave'

  switch (phase) {
    case 'listening':
      return 'wave'
    case 'transcribing':
    case 'thinking':
      return 'review'
    case 'speaking':
      return 'wave'
    case 'prompt_ready':
      return 'jump'
    case 'error':
      return 'failed'
    default:
      return 'idle'
  }
}
