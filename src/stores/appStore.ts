import { create } from 'zustand'

export type PipelineState = 'idle' | 'recording' | 'transcribing' | 'polishing' | 'outputting'

export type SttProvider =
  | 'volcengine-flash'
  | 'volcengine-standard'
  | 'cloud-opus'
  | 'local-whisper'
  | 'deepgram'
  | 'assemblyai'
  | 'glm-asr'
  | 'openai-whisper'
  | 'groq-whisper'
  | 'siliconflow'
  | 'cloud'
export type LlmProvider =
  | 'zhipu'
  | 'deepseek'
  | 'siliconflow'
  | 'openai'
  | 'gemini'
  | 'moonshot'
  | 'qwen'
  | 'groq'
  | 'claude'
  | 'ollama'
  | 'openrouter'
  | 'cloud'
export type OutputMode = 'keyboard' | 'clipboard'
export type HotkeyMode = 'hold' | 'toggle'
export type Theme = 'light' | 'dark' | 'system'
export type PromptMode = 'direct' | 'codex' | 'claude' | 'structured' | 'ask'
export type PromptRole = 'default' | 'software_engineer' | 'product_manager' | 'qa' | 'researcher'

export interface HistoryEntry {
  id: number
  created_at: string
  app_name: string
  app_type: string
  raw_text: string
  polished_text: string
  corrected_text: string | null
  corrected_at: string | null
  language: string | null
  duration_ms: number | null
  stt_provider: string | null
  llm_provider: string | null
  prompt_mode: PromptMode | null
}

export interface HistoryStats {
  total_entries: number
  total_duration_ms: number
  total_characters: number
  estimated_saved_ms: number
  average_chars_per_minute: number
  month_entries: number
  month_duration_ms: number
  month_characters: number
  month_llm_input_tokens: number
  month_llm_output_tokens: number
  month_stt_cost_cny: number
  month_llm_cost_usd: number
  total_llm_input_tokens: number
  total_llm_output_tokens: number
  total_stt_cost_cny: number
  total_llm_cost_usd: number
}

export interface TermCount {
  term: string
  count: number
}

export interface TopicCluster {
  label: string
  score: number
  keywords: string[]
  sample_texts: string[]
}

export interface WeightedLabel {
  label: string
  score: number
}

export interface LanguageCount {
  language: string
  count: number
}

export interface CorpusProfile {
  total_entries: number
  processed_until_id: number
  frequent_terms: TermCount[]
  topic_clusters: TopicCluster[]
  thought_patterns: WeightedLabel[]
  semantic_preferences: WeightedLabel[]
  language_breakdown: LanguageCount[]
}

export interface DailyCorpusSummary {
  date: string
  entry_count: number
  top_terms: TermCount[]
  top_topics: TopicCluster[]
  key_points: string[]
  todo_items: string[]
  inspiration_cards: string[]
  language_breakdown: LanguageCount[]
}

export interface CorpusArchive {
  key: string
  label: string
  period: 'day' | 'week' | string
  entry_count: number
  total_characters: number
  language_breakdown: LanguageCount[]
  source_apps: string[]
  full_text: string
}

export interface VocabularyProgressPoint {
  label: string
  entry_count: number
  total_tokens: number
  unique_terms: number
  lexical_diversity: number
  average_entry_characters: number
}

export interface CorpusInsights {
  last_updated_at: string
  profile: CorpusProfile
  recent_daily_summaries: DailyCorpusSummary[]
  recent_daily_archives: CorpusArchive[]
  recent_weekly_archives: CorpusArchive[]
  vocabulary_progress: VocabularyProgressPoint[]
}

export type MemoryType = 'personal' | 'project'
export type MemoryOrigin = 'local' | 'ai' | 'manual'

export interface MemoryEntryCard {
  id: number
  stable_key: string
  memory_type: MemoryType
  source: string
  summary: string
  tags: string[]
  confidence: number
  created_at: string
  last_used_at: string | null
  enabled: boolean
  origin: MemoryOrigin
}

export interface LearningProfile {
  total_entries: number
  average_chars_per_minute: number
  recent_chars_per_minute: number
  focus_themes: WeightedLabel[]
  expression_preferences: WeightedLabel[]
  domain_terms: TermCount[]
  suggested_dictionary_terms: TermCount[]
}

export interface MemoryDiagnostics {
  backend: string
  total_items: number
  last_processed_history_id: number
  last_updated_at: string
  last_ai_summary_status: string
  last_ai_summary_at: string | null
  last_ai_summary_error: string | null
  last_screenshot_status: string
  last_screenshot_at: string | null
  last_screenshot_message: string | null
  last_voice_verification_status: string
  last_voice_verification_at: string | null
  last_voice_verification_score: number | null
  last_voice_verification_message: string | null
}

export interface MemoryCenter {
  last_updated_at: string
  profile: LearningProfile
  recent_memories: MemoryEntryCard[]
  project_memories: MemoryEntryCard[]
  diagnostics: MemoryDiagnostics
}

export interface VoiceSampleCard {
  id: number
  sample_index: number
  duration_ms: number
  quality_score: number
  created_at: string
}

export interface VoiceProfileCard {
  profile_id: string
  account_user_id: string | null
  display_name: string
  is_primary: boolean
  enabled: boolean
  sync_mode: string
  sample_count: number
  enrollment_status: string
  threshold: number
  created_at: string
  updated_at: string
  last_verified_at: string | null
  last_verification_score: number | null
  samples: VoiceSampleCard[]
}

export interface VoiceIdentityDiagnostics {
  engine: string
  service_status: string
  service_message: string | null
  last_verification_status: string
  last_verification_score: number | null
  last_verification_at: string | null
  active_profile_id: string | null
}

export interface VoiceIdentityCenter {
  enabled: boolean
  sync_mode: string
  free_profile_limit: number
  can_use_cloud_sync: boolean
  profiles: VoiceProfileCard[]
  diagnostics: VoiceIdentityDiagnostics
}

export interface ArchiveSearchResults {
  daily: CorpusArchive[]
  weekly: CorpusArchive[]
}

export interface DictionaryEntry {
  id: number
  word: string
  pronunciation: string | null
}

export interface AppConfig {
  stt_provider: SttProvider
  stt_api_key: string
  stt_language: string
  stt_correction_enabled: boolean
  stt_corrections: Array<{ from: string; to: string; enabled: boolean }>
  audio_input_device: string
  tts_provider: string
  tts_api_key: string
  tts_app_id: string
  tts_voice_type: string
  tts_cluster: string
  tts_enabled: boolean
  tts_auto_play: boolean
  llm_provider: LlmProvider
  llm_api_key: string
  llm_model: string
  llm_base_url: string
  prompt_mode: PromptMode
  prompt_role: PromptRole
  polish_enabled: boolean
  translate_enabled: boolean
  target_lang: string
  hotkey: string
  translate_hotkey: string
  prompt_hotkey: string
  ask_hotkey: string
  screenshot_hotkey: string
  stop_hotkey: string
  hotkey_mode: HotkeyMode
  output_mode: OutputMode
  selected_text_enabled: boolean
  auto_intent_enabled: boolean
  long_term_memory_enabled: boolean
  project_memory_enabled: boolean
  ai_memory_summary_enabled: boolean
  voice_identity_enabled: boolean
  voice_sync_mode: string
  theme: Theme
  auto_start: boolean
  close_to_tray: boolean
  start_minimized: boolean
  max_recording_seconds: number
  ui_language: string
  capsule_auto_hide: boolean
  voice_profile_enabled: boolean
  voice_profile_inbox_dir: string
  voice_profile_min_duration_seconds: number
  voice_profile_min_quality_score: number
}

export type TestStatus = 'idle' | 'testing' | 'success' | 'error'

interface AppState {
  // Pipeline
  pipelineState: PipelineState
  setPipelineState: (state: PipelineState) => void

  // Recording
  audioVolume: number
  setAudioVolume: (v: number) => void
  partialTranscript: string
  setPartialTranscript: (t: string) => void
  finalTranscript: string
  setFinalTranscript: (t: string) => void
  polishedText: string
  setPolishedText: (t: string) => void
  appendPolishedChunk: (chunk: string) => void
  recordingDuration: number
  setRecordingDuration: (d: number) => void
  targetApp: string
  setTargetApp: (app: string) => void
  quickAnswer: { question: string; answer: string } | null
  setQuickAnswer: (payload: { question: string; answer: string } | null) => void

  // Config
  config: AppConfig
  setConfig: (config: AppConfig) => void
  updateConfig: (partial: Partial<AppConfig>) => void

  // History
  history: HistoryEntry[]
  setHistory: (h: HistoryEntry[]) => void
  historyStats: HistoryStats
  setHistoryStats: (stats: HistoryStats) => void

  // Dictionary
  dictionary: DictionaryEntry[]
  setDictionary: (d: DictionaryEntry[]) => void

  // Onboarding
  onboardingCompleted: boolean
  setOnboardingCompleted: (done: boolean) => void
  onboardingStep: number
  setOnboardingStep: (step: number) => void
  onboardingMode: 'cloud' | 'byok' | null
  setOnboardingMode: (mode: 'cloud' | 'byok' | null) => void

  // Capsule
  capsuleExpanded: boolean
  setCapsuleExpanded: (expanded: boolean) => void

  // Connection test status
  sttTestStatus: TestStatus
  setSttTestStatus: (s: TestStatus) => void
  llmTestStatus: TestStatus
  setLlmTestStatus: (s: TestStatus) => void

  // Latency benchmark results (ms), null = not yet measured
  sttLatencyMs: number | null
  setSttLatencyMs: (ms: number | null) => void
  llmLatencyMs: number | null
  setLlmLatencyMs: (ms: number | null) => void

  // LLM model list cache (persists across tab switches)
  llmModels: string[]
  setLlmModels: (models: string[]) => void

  // Pipeline error
  pipelineError: string | null
  setPipelineError: (error: string | null) => void

  // macOS Accessibility permission
  accessibilityTrusted: boolean
  setAccessibilityTrusted: (trusted: boolean) => void

  // Context menu
  contextMenuOpen: boolean
  setContextMenuOpen: (open: boolean) => void
  contextMenuReady: boolean
  setContextMenuReady: (ready: boolean) => void

  // Reset recording state
  resetRecording: () => void

  // Config snapshot for dirty detection
  savedConfig: AppConfig | null
  setSavedConfig: (config: AppConfig) => void
  resetConfig: () => void
}

const isMac =
  typeof navigator !== 'undefined' && navigator.platform.toUpperCase().indexOf('MAC') >= 0

const defaultConfig: AppConfig = {
  stt_provider: 'cloud-opus',
  stt_api_key: '',
  stt_language: 'multi',
  stt_correction_enabled: false,
  stt_corrections: [],
  audio_input_device: '',
  tts_provider: 'volcengine',
  tts_api_key: '',
  tts_app_id: '',
  tts_voice_type: 'zh_female_vv_uranus_bigtts',
  tts_cluster: 'volcano_tts',
  tts_enabled: true,
  tts_auto_play: true,
  llm_provider: 'deepseek',
  llm_api_key: '',
  llm_model: 'deepseek-v4-flash',
  llm_base_url: 'https://api.deepseek.com/v1',
  prompt_mode: 'direct',
  prompt_role: 'default',
  polish_enabled: true,
  translate_enabled: false,
  target_lang: 'en',
  hotkey: isMac ? 'Alt+/' : 'AltRight',
  translate_hotkey: isMac ? 'Alt+1' : 'Ctrl+Shift+1',
  prompt_hotkey: isMac ? 'Alt+2' : 'Ctrl+Shift+2',
  ask_hotkey: isMac ? 'Alt+3' : 'Ctrl+Shift+3',
  screenshot_hotkey: isMac ? 'Alt+4' : 'Ctrl+Shift+4',
  stop_hotkey: isMac ? 'Alt+/' : 'AltRight',
  hotkey_mode: isMac ? 'hold' : 'toggle',
  output_mode: 'keyboard',
  selected_text_enabled: false,
  auto_intent_enabled: false,
  long_term_memory_enabled: true,
  project_memory_enabled: true,
  ai_memory_summary_enabled: true,
  voice_identity_enabled: true,
  voice_sync_mode: 'local_only',
  theme: 'system',
  auto_start: false,
  close_to_tray: true,
  start_minimized: false,
  max_recording_seconds: 180,
  ui_language: 'zh',
  capsule_auto_hide: false,
  voice_profile_enabled: false,
  voice_profile_inbox_dir: '',
  voice_profile_min_duration_seconds: 3,
  voice_profile_min_quality_score: 0.65,
}

export const useAppStore = create<AppState>((set) => ({
  pipelineState: 'idle',
  setPipelineState: (pipelineState) => set({ pipelineState }),

  audioVolume: 0,
  setAudioVolume: (audioVolume) => set({ audioVolume }),
  partialTranscript: '',
  setPartialTranscript: (partialTranscript) => set({ partialTranscript }),
  finalTranscript: '',
  setFinalTranscript: (finalTranscript) => set({ finalTranscript }),
  polishedText: '',
  setPolishedText: (polishedText) => set({ polishedText }),
  appendPolishedChunk: (chunk) => set((s) => ({ polishedText: s.polishedText + chunk })),
  recordingDuration: 0,
  setRecordingDuration: (recordingDuration) => set({ recordingDuration }),
  targetApp: '',
  setTargetApp: (targetApp) => set({ targetApp }),
  quickAnswer: null,
  setQuickAnswer: (quickAnswer) => set({ quickAnswer }),

  config: defaultConfig,
  setConfig: (config) => set({ config }),
  updateConfig: (partial) => set((s) => ({ config: { ...s.config, ...partial } })),

  history: [],
  setHistory: (history) => set({ history }),
  historyStats: {
    total_entries: 0,
    total_duration_ms: 0,
    total_characters: 0,
    estimated_saved_ms: 0,
    average_chars_per_minute: 0,
    month_entries: 0,
    month_duration_ms: 0,
    month_characters: 0,
    month_llm_input_tokens: 0,
    month_llm_output_tokens: 0,
    month_stt_cost_cny: 0,
    month_llm_cost_usd: 0,
    total_llm_input_tokens: 0,
    total_llm_output_tokens: 0,
    total_stt_cost_cny: 0,
    total_llm_cost_usd: 0,
  },
  setHistoryStats: (historyStats) => set({ historyStats }),

  dictionary: [],
  setDictionary: (dictionary) => set({ dictionary }),

  onboardingCompleted: false,
  setOnboardingCompleted: (onboardingCompleted) => set({ onboardingCompleted }),
  onboardingStep: 0,
  setOnboardingStep: (onboardingStep) => set({ onboardingStep }),
  onboardingMode: null,
  setOnboardingMode: (onboardingMode) => set({ onboardingMode }),

  capsuleExpanded: false,
  setCapsuleExpanded: (capsuleExpanded) => set({ capsuleExpanded }),

  sttTestStatus: 'idle',
  setSttTestStatus: (sttTestStatus) => set({ sttTestStatus }),
  llmTestStatus: 'idle',
  setLlmTestStatus: (llmTestStatus) => set({ llmTestStatus }),

  sttLatencyMs: null,
  setSttLatencyMs: (sttLatencyMs) => set({ sttLatencyMs }),
  llmLatencyMs: null,
  setLlmLatencyMs: (llmLatencyMs) => set({ llmLatencyMs }),

  llmModels: [],
  setLlmModels: (llmModels) => set({ llmModels }),

  pipelineError: null,
  setPipelineError: (pipelineError) => set({ pipelineError }),

  accessibilityTrusted: true,
  setAccessibilityTrusted: (accessibilityTrusted) => set({ accessibilityTrusted }),

  contextMenuOpen: false,
  setContextMenuOpen: (contextMenuOpen) => set({ contextMenuOpen }),
  contextMenuReady: false,
  setContextMenuReady: (contextMenuReady) => set({ contextMenuReady }),

  resetRecording: () =>
    set({
      audioVolume: 0,
      partialTranscript: '',
      finalTranscript: '',
      polishedText: '',
      recordingDuration: 0,
    }),

  savedConfig: null,
  setSavedConfig: (savedConfig) => set({ savedConfig }),
  resetConfig: () => set((s) => (s.savedConfig ? { config: { ...s.savedConfig } } : {})),
}))
