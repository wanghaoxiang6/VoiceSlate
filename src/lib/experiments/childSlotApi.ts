import { invoke } from '@tauri-apps/api/core'

export interface ChildSlotRequestBase {
  session_id: string
  locale: string
  child_age_range?: string | null
  project_context?: string | null
  prompt_language?: string | null
  experiment_flags: Record<string, boolean>
  continue_session?: boolean
}

export interface ChildSlotInput extends ChildSlotRequestBase {
  input_type: string
  raw_text: string
  audio_ref?: string | null
}

export interface ChildSlotAudioInput extends ChildSlotRequestBase {
  audio_pcm_base64: string
}

export interface ChildSlotSessionState {
  session_id: string
  turn_index: number
  max_follow_up_turns: number
  should_continue: boolean
  next_action: 'retry' | 'follow_up' | 'done' | string
  route_kind: string
  prompt_ready: boolean
  completion_score: number
  selected_skill: string
  generated_prompt?: string | null
  goal_summary: string
  confirmed_slots: Record<string, string>
  missing_slots: string[]
  last_question?: string | null
  latest_child_utterance?: string | null
  latest_follow_up_question?: string | null
}

export interface ChildProductLayer {
  route_kind: string
  short_reply: string
  next_step: string
  gentle_tech_hint?: string | null
  spoken_reply: string
  final_reply?: string | null
  prompt_title?: string | null
}

export interface ChildTtsResult {
  provider: string
  voice_type: string
  mime_type: string
  audio_base64: string
}

export interface ChildSlotOutput {
  input_type: string
  original_text: string
  transcribed_text?: string | null
  cleaned_fragments?: string[]
  understanding?: {
    explicit_from_child: Record<string, unknown>
    inferred_from_context: Record<string, unknown>
    uncertain_or_missing: Record<string, unknown>
  }
  structured_prompt?: string
  child_voice_version?: string
  uncertainty?: {
    confidence_score: number
  }
  follow_up_questions?: string[]
  session?: ChildSlotSessionState | null
  child_response?: ChildProductLayer | null
  model_trace?: {
    prompt_tokens: number
    completion_tokens: number
  }
  error_code?: string | null
}

export async function invokeChildVoiceSlot(
  input: ChildSlotInput
): Promise<ChildSlotOutput> {
  try {
    return await invoke<ChildSlotOutput>('process_child_voice_text', {
      input,
    })
  } catch (error) {
    console.error('Failed to invoke child voice text slot:', error)
    return {
      input_type: input.input_type,
      original_text: input.raw_text,
      error_code: 'SLOT_INTERNAL_ERROR',
    }
  }
}

export async function invokeChildVoiceAudioSlot(
  input: ChildSlotAudioInput
): Promise<ChildSlotOutput> {
  try {
    return await invoke<ChildSlotOutput>('process_child_voice_audio', {
      input,
    })
  } catch (error) {
    console.error('Failed to invoke child voice audio slot:', error)
    return {
      input_type: 'audio',
      original_text: '',
      error_code: 'ASR_FAILED',
    }
  }
}

export async function synthesizeChildTts(
  text: string,
  voiceType?: string | null
): Promise<ChildTtsResult> {
  return invoke<ChildTtsResult>('synthesize_child_tts', {
    input: {
      text,
      voice_type: voiceType ?? null,
      auto_play: false,
    },
  })
}
