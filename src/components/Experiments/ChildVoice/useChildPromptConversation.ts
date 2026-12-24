import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from 'react'

import {
  type ChildProductLayer,
  type ChildSlotOutput,
  invokeChildVoiceAudioSlot,
  invokeChildVoiceSlot,
  synthesizeChildTts,
} from '../../../lib/experiments/childSlotApi'
import { isTauriRuntime, pauseHotkey, resumeHotkey } from '../../../lib/tauri'
import { type ChildSlotAudioArtifacts } from './audioUtils'
import { useChildSlotRecorder } from './useChildSlotRecorder'

export type SlotPhase =
  | 'idle'
  | 'listening'
  | 'transcribing'
  | 'thinking'
  | 'speaking'
  | 'waiting_child'
  | 'prompt_ready'
  | 'error'

export type MessageRole = 'child' | 'ai'
export type MessageTone = 'normal' | 'error' | 'success'

export interface ConversationItem {
  id: string
  role: MessageRole
  text: string
  tone?: MessageTone
}

export interface ScenarioPreset {
  label: string
  text: string
}

export const QUICK_EXAMPLES: ScenarioPreset[] = [
  { label: '做动画', text: '我想做一个会转的星球动画。' },
  { label: '改颜色', text: '我想点一下按钮就让小球变成红色。' },
  { label: '点按钮', text: '我想做一个点一下就会跳起来的按钮。' },
  { label: '看代码', text: '这段代码是什么意思？' },
  { label: '做 AI', text: '我想做一个会听懂我说话的小功能。' },
]

const FIXED_LOCALE = 'zh-CN'
const FIXED_CHILD_AGE_RANGE = '4-6'
const FIXED_PROMPT_LANGUAGE = 'zh'
const FIXED_STRICT_PRESERVE = true

export function useChildPromptConversation() {
  const [sessionId, setSessionId] = useState(createSessionId())
  const [draftText, setDraftText] = useState('')
  const [slotPhase, setSlotPhase] = useState<SlotPhase>('idle')
  const [result, setResult] = useState<ChildSlotOutput | null>(null)
  const [conversation, setConversation] = useState<ConversationItem[]>([
    createAiMessage(
      '你好，我们先把想法说清楚。',
      '我会问很少的问题，信息够了就整理成可以给 Codex 或 Claude 的 prompt。'
    ),
  ])
  const [activeFollowUp, setActiveFollowUp] = useState<string | null>(null)
  const [errorMessage, setErrorMessage] = useState<string | null>(null)
  const [isSpeakingReply, setIsSpeakingReply] = useState(false)
  const [loading, setLoading] = useState(false)
  const [promptExpanded, setPromptExpanded] = useState(false)
  const [copyState, setCopyState] = useState<'idle' | 'copied' | 'failed'>('idle')

  const messagesRef = useRef<HTMLDivElement | null>(null)
  const utteranceRef = useRef<SpeechSynthesisUtterance | null>(null)
  const audioRef = useRef<HTMLAudioElement | null>(null)
  const audioUrlRef = useRef<string | null>(null)
  const activeFollowUpRef = useRef<string | null>(null)
  const playbackIdRef = useRef(0)

  const speechSupported = useMemo(
    () => typeof window !== 'undefined' && 'speechSynthesis' in window,
    []
  )

  const recorder = useChildSlotRecorder({
    onSpeechCaptured: (artifacts) => {
      void handleRecordedSpeech(artifacts)
    },
  })

  useEffect(() => {
    activeFollowUpRef.current = activeFollowUp
  }, [activeFollowUp])

  useEffect(() => {
    const container = messagesRef.current
    if (!container) return

    window.requestAnimationFrame(() => {
      container.scrollTo({
        top: container.scrollHeight,
        behavior: 'smooth',
      })
    })
  }, [conversation, slotPhase, activeFollowUp, loading, isSpeakingReply])

  useEffect(() => {
    if (!isTauriRuntime()) return

    const pauseTimer = window.setTimeout(() => {
      pauseHotkey().catch(() => undefined)
    }, 1200)

    return () => {
      window.clearTimeout(pauseTimer)
      resumeHotkey().catch(() => undefined)
    }
  }, [])

  useEffect(() => {
    function handleWindowKeyDown(event: KeyboardEvent) {
      if (event.key !== 'F9' || event.repeat) return

      event.preventDefault()
      if (loading || recorder.loading) return

      if (recorder.listening) {
        void handleStopListening()
      } else {
        void handleStartListening()
      }
    }

    window.addEventListener('keydown', handleWindowKeyDown)
    return () => window.removeEventListener('keydown', handleWindowKeyDown)
  }, [loading, recorder.listening, recorder.loading])

  useEffect(() => {
    return () => {
      stopReplyPlayback()
    }
  }, [])

  async function handleSendText(textOverride?: string) {
    const trimmed = (textOverride ?? draftText).trim()
    if (!trimmed || loading) return

    stopReplyPlayback()
    setLoading(true)
    setErrorMessage(null)
    setSlotPhase('thinking')
    appendConversation({ role: 'child', text: trimmed })
    setDraftText('')
    setCopyState('idle')

    try {
      const response = await invokeChildVoiceSlot({
        session_id: sessionId,
        input_type: 'text',
        raw_text: trimmed,
        locale: FIXED_LOCALE,
        child_age_range: FIXED_CHILD_AGE_RANGE,
        prompt_language: FIXED_PROMPT_LANGUAGE,
        project_context: 'child_coding',
        continue_session: shouldContinueSession(result),
        experiment_flags: {
          use_strict_preserve: FIXED_STRICT_PRESERVE,
        },
      })

      await applyOutput(response, trimmed, true)
    } catch (error) {
      handleRuntimeError(error)
    } finally {
      setLoading(false)
    }
  }

  async function handleRecordedSpeech(artifacts: ChildSlotAudioArtifacts) {
    stopReplyPlayback()
    setLoading(true)
    setErrorMessage(null)
    setSlotPhase('transcribing')
    setCopyState('idle')

    try {
      const response = await invokeChildVoiceAudioSlot({
        session_id: sessionId,
        audio_pcm_base64: artifacts.pcmBase64,
        locale: FIXED_LOCALE,
        child_age_range: FIXED_CHILD_AGE_RANGE,
        prompt_language: FIXED_PROMPT_LANGUAGE,
        project_context: 'child_coding',
        continue_session: shouldContinueSession(result),
        experiment_flags: {
          use_strict_preserve: FIXED_STRICT_PRESERVE,
        },
      })

      const childUtterance =
        response.transcribed_text?.trim() || response.original_text.trim()

      await applyOutput(response, childUtterance, false)
    } catch (error) {
      handleRuntimeError(error)
    } finally {
      setLoading(false)
    }
  }

  async function applyOutput(
    response: ChildSlotOutput,
    childUtterance: string,
    childAlreadyAdded: boolean
  ) {
    setResult(response)

    if (!childAlreadyAdded && childUtterance) {
      appendConversation({ role: 'child', text: childUtterance })
    }

    if (response.error_code) {
      const nextError = describeError(response.error_code)
      setErrorMessage(nextError)
      setSlotPhase('error')
      appendConversation({ role: 'ai', text: nextError, tone: 'error' })
      return
    }

    const promptReady = Boolean(response.session?.prompt_ready)
    const followUpQuestion =
      !promptReady && response.session?.should_continue
        ? response.session.latest_follow_up_question ?? null
        : null

    const childResponse = response.child_response
    if (childResponse) {
      appendConversation({
        role: 'ai',
        text: buildSystemMessage(childResponse, followUpQuestion, promptReady),
        tone: promptReady ? 'success' : 'normal',
      })

      await speakReply(buildSpokenReply(childResponse, followUpQuestion))
    }

    if (promptReady) {
      setActiveFollowUp(null)
      setPromptExpanded(false)
      setSlotPhase('prompt_ready')
      return
    }

    if (followUpQuestion) {
      setActiveFollowUp(followUpQuestion)
      setSlotPhase('waiting_child')
      return
    }

    setActiveFollowUp(null)
    setSlotPhase('idle')
  }

  async function handleStartListening() {
    stopReplyPlayback()
    setErrorMessage(null)
    setSlotPhase('listening')
    try {
      await recorder.startListening()
    } catch (error) {
      handleRuntimeError(error)
    }
  }

  async function handleStopListening() {
    await recorder.pauseListening()
    setSlotPhase(activeFollowUpRef.current ? 'waiting_child' : 'idle')
  }

  function handleNewSession() {
    if (recorder.listening) {
      void recorder.pauseListening()
    }

    stopReplyPlayback()
    setSessionId(createSessionId())
    setDraftText('')
    setResult(null)
    setActiveFollowUp(null)
    setErrorMessage(null)
    setSlotPhase('idle')
    setPromptExpanded(false)
    setCopyState('idle')
    setConversation([
      createAiMessage(
        '新对话开始了。',
        '说出一个想做的项目，我会帮你问清楚，再整理成可执行 prompt。'
      ),
    ])
    recorder.resetRecording()
  }

  function handleContinueAfterPrompt() {
    setSlotPhase('idle')
    setPromptExpanded(false)
    setDraftText('')
  }

  async function handleCopyPrompt() {
    const prompt = result?.session?.generated_prompt
    if (!prompt) return

    try {
      await navigator.clipboard.writeText(prompt)
      setCopyState('copied')
    } catch {
      setCopyState('failed')
    }
  }

  function handleComposerKeyDown(
    event: ReactKeyboardEvent<HTMLTextAreaElement>
  ) {
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault()
      void handleSendText()
    }
  }

  function appendConversation(item: Omit<ConversationItem, 'id'>) {
    setConversation((current) => [
      ...current,
      {
        id: createMessageId(),
        ...item,
      },
    ])
  }

  function handleRuntimeError(error: unknown) {
    const message = error instanceof Error ? error.message : String(error)
    const friendly = message || '刚才处理失败了，再试一次。'
    setErrorMessage(friendly)
    setSlotPhase('error')
    appendConversation({ role: 'ai', text: friendly, tone: 'error' })
  }

  function stopReplyPlayback(invalidate = true) {
    if (invalidate) {
      playbackIdRef.current += 1
    }

    if (audioRef.current) {
      audioRef.current.pause()
      audioRef.current = null
    }

    if (audioUrlRef.current) {
      URL.revokeObjectURL(audioUrlRef.current)
      audioUrlRef.current = null
    }

    if (speechSupported) {
      window.speechSynthesis.cancel()
      utteranceRef.current = null
    }

    setIsSpeakingReply(false)
  }

  async function speakReply(text: string) {
    const trimmed = text.trim()
    if (!trimmed) return

    stopReplyPlayback()
    const playbackId = playbackIdRef.current + 1
    playbackIdRef.current = playbackId
    setIsSpeakingReply(true)
    setSlotPhase('speaking')

    if (isTauriRuntime()) {
      let audioStarted = false
      try {
        const audio = await synthesizeChildTts(trimmed)
        if (playbackIdRef.current !== playbackId) return

        const blob = new Blob([base64ToBytes(audio.audio_base64)], {
          type: audio.mime_type || 'audio/mpeg',
        })
        const url = URL.createObjectURL(blob)
        const player = new Audio(url)

        audioRef.current = player
        audioUrlRef.current = url
        player.onplaying = () => {
          audioStarted = true
        }
        player.onended = () => {
          if (playbackIdRef.current !== playbackId) return
          stopReplyPlayback(false)
          setSlotPhase(activeFollowUpRef.current ? 'waiting_child' : 'idle')
        }
        player.onerror = () => {
          if (playbackIdRef.current !== playbackId) return
          stopReplyPlayback(false)
          if (!audioStarted) {
            fallbackSpeechSynthesis(trimmed, playbackId)
          }
        }
        await player.play()
        return
      } catch {
        if (playbackIdRef.current === playbackId && !audioStarted) {
          stopReplyPlayback(false)
          fallbackSpeechSynthesis(trimmed, playbackId)
          return
        }
      }
    }

    fallbackSpeechSynthesis(trimmed, playbackId)
  }

  function fallbackSpeechSynthesis(text: string, playbackId: number) {
    if (!speechSupported || playbackIdRef.current !== playbackId) {
      setIsSpeakingReply(false)
      setSlotPhase(activeFollowUpRef.current ? 'waiting_child' : 'idle')
      return
    }

    const utterance = new SpeechSynthesisUtterance(text)
    utterance.lang = FIXED_LOCALE
    utterance.rate = 0.96
    utterance.pitch = 1.04
    utterance.onend = () => {
      if (playbackIdRef.current !== playbackId) return
      stopReplyPlayback(false)
      setSlotPhase(activeFollowUpRef.current ? 'waiting_child' : 'idle')
    }
    utterance.onerror = () => {
      if (playbackIdRef.current !== playbackId) return
      stopReplyPlayback(false)
      setSlotPhase(activeFollowUpRef.current ? 'waiting_child' : 'idle')
    }

    utteranceRef.current = utterance
    window.speechSynthesis.speak(utterance)
  }

  const lastChildResponse = result?.child_response ?? null
  const generatedPrompt = result?.session?.generated_prompt ?? null
  const visibleError = errorMessage || recorder.recorderError
  const visibleStatus = describePhase(slotPhase, recorder.listening)
  const workingStatus = describeWorkingState(slotPhase)
  const composerPlaceholder = activeFollowUp
    ? `先回答这个问题：${activeFollowUp}`
    : '按 F9 说话，或者直接输入一句话'

  return {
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
    sessionId,
    setDraftText,
    setPromptExpanded,
    slotPhase,
    speakReply,
    stopReplyPlayback,
    visibleError,
    visibleStatus,
    workingStatus,
  }
}

export function createAiMessage(line1: string, line2?: string): ConversationItem {
  return {
    id: createMessageId(),
    role: 'ai',
    text: [line1, line2].filter(Boolean).join('\n'),
  }
}

export function buildSystemMessage(
  response: ChildProductLayer,
  followUpQuestion?: string | null,
  promptReady = false
) {
  if (promptReady) {
    return response.final_reply || response.short_reply
  }

  const lines = [response.short_reply]
  const normalizedNextStep = normalizeQuestion(response.next_step)
  const normalizedFollowUp = normalizeQuestion(followUpQuestion)

  if (response.next_step) {
    lines.push(`下一步：${response.next_step}`)
  }

  if (
    followUpQuestion &&
    normalizedFollowUp &&
    normalizedFollowUp !== normalizedNextStep
  ) {
    lines.push(followUpQuestion)
  } else if (response.gentle_tech_hint) {
    lines.push(`小提示：${response.gentle_tech_hint}`)
  }

  return lines.filter(Boolean).join('\n')
}

export function buildSpokenReply(
  response: ChildProductLayer,
  followUpQuestion?: string | null
) {
  const normalizedSpoken = normalizeQuestion(response.spoken_reply)
  const normalizedFollowUp = normalizeQuestion(followUpQuestion)

  if (normalizedFollowUp && normalizedSpoken.includes(normalizedFollowUp)) {
    return response.spoken_reply
  }

  return [response.spoken_reply, followUpQuestion].filter(Boolean).join(' ')
}

export function describePermission(state: 'unknown' | 'granted' | 'denied') {
  if (state === 'granted') return '已授权'
  if (state === 'denied') return '已拒绝'
  return '待申请'
}

export function describePhase(phase: SlotPhase, listening: boolean) {
  if (listening) return '正在听你说'

  switch (phase) {
    case 'transcribing':
      return '正在转文字'
    case 'thinking':
      return 'AI 正在理解'
    case 'speaking':
      return '正在朗读'
    case 'waiting_child':
      return '等你继续说'
    case 'prompt_ready':
      return 'prompt 已准备好'
    case 'error':
      return '需要重试'
    default:
      return '准备好了'
  }
}

export function describeWorkingState(phase: SlotPhase) {
  switch (phase) {
    case 'transcribing':
      return '正在把语音转成文字'
    case 'thinking':
      return 'AI 正在理解需求'
    case 'speaking':
      return '正在朗读'
    default:
      return '正在处理'
  }
}

function shouldContinueSession(result: ChildSlotOutput | null) {
  return result?.session?.next_action === 'follow_up'
}

function createSessionId() {
  return `exp_child_${Date.now()}`
}

function createMessageId() {
  return `${Date.now()}_${Math.random().toString(36).slice(2, 8)}`
}

function describeError(errorCode: string) {
  switch (errorCode) {
    case 'INPUT_TOO_SHORT':
      return '这句话有点短，再多说一点试试。'
    case 'INPUT_TOO_NOISY':
      return '周围有点吵，靠近麦克风再说一次。'
    case 'ASR_FAILED':
      return '这次没有成功转成文字，再说一次试试。'
    case 'MODEL_API_FAILED':
      return 'AI 这次没回上来，稍后再试一下。'
    case 'SLOT_INTERNAL_ERROR':
      return '刚才处理失败了，再试一次。'
    default:
      return `发生了一个问题：${errorCode}`
  }
}

function base64ToBytes(base64: string): Uint8Array {
  const raw = window.atob(base64)
  const bytes = new Uint8Array(raw.length)

  for (let index = 0; index < raw.length; index += 1) {
    bytes[index] = raw.charCodeAt(index)
  }

  return bytes
}

function normalizeQuestion(value?: string | null): string {
  return (value ?? '')
    .replace(/^下一步[:：]\s*/, '')
    .replace(/[。！？!?，,\s]/g, '')
    .trim()
}
