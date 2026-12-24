import { invoke } from '@tauri-apps/api/core'
import type {
  ArchiveSearchResults,
  AppConfig,
  CorpusInsights,
  DictionaryEntry,
  HistoryEntry,
  HistoryStats,
  MemoryCenter,
  MemoryType,
  VoiceIdentityCenter,
  VoiceProfileCard,
} from '../stores/appStore'

export interface ScreenshotCapture {
  path: string
  file_name: string
  captured_at: string
  width: number
  height: number
  display_name: string
}

export interface ScreenshotSelection {
  x: number
  y: number
  width: number
  height: number
}

export interface UpsertMemoryInput {
  memory_type: MemoryType
  source: string
  summary: string
  tags: string[]
  confidence: number
}

export interface VoiceProfileSampleRequest {
  profileId?: string | null
  sampleIndex: number
  durationMs?: number
  displayName?: string | null
  syncMode?: string | null
}

export interface AudioInputHealthReport {
  device_name: string
  sample_rate: number
  channels: number
  duration_ms: number
  sample_count: number
  peak: number
  rms: number
  peak_db: number
  rms_db: number
  non_silent_ratio: number
  verdict: 'ready' | 'low' | 'too_low' | string
  message: string
}

export function isTauriRuntime(): boolean {
  if (typeof window === 'undefined') return false
  return '__TAURI_INTERNALS__' in window || '__TAURI__' in window
}

// Pipeline commands
export async function startRecording(): Promise<void> {
  return invoke('start_recording')
}

export async function stopRecording(): Promise<void> {
  return invoke('stop_recording')
}

export async function runTextCommand(text: string): Promise<void> {
  return invoke('run_text_command', { text })
}

export async function captureScreenshot(): Promise<void> {
  return invoke('capture_screenshot')
}

export async function completeScreenshotCapture(
  selection: ScreenshotSelection,
): Promise<ScreenshotCapture> {
  return invoke('complete_screenshot_capture', { selection })
}

export async function cancelScreenshotCapture(): Promise<void> {
  return invoke('cancel_screenshot_capture')
}

export async function abortRecording(): Promise<void> {
  return invoke('abort_recording')
}

// Config commands
export async function getConfig(): Promise<AppConfig> {
  return invoke('get_config')
}

export async function updateConfig(config: AppConfig): Promise<void> {
  return invoke('update_config', { config })
}

export async function listAudioInputDevices(): Promise<string[]> {
  return invoke('list_audio_input_devices')
}

export async function measureAudioInputHealth(
  audioInputDevice?: string | null,
  durationMs = 5000,
): Promise<AudioInputHealthReport> {
  return invoke('measure_audio_input_health', {
    audioInputDevice: audioInputDevice || null,
    durationMs,
  })
}

// Connection test
export async function testSttConnection(apiKey: string, provider: string): Promise<boolean> {
  return invoke('test_stt_connection', { apiKey, provider })
}

export async function testLlmConnection(
  apiKey: string,
  provider: string,
  baseUrl: string,
  model: string,
): Promise<boolean> {
  return invoke('test_llm_connection', { apiKey, provider, baseUrl, model })
}

// Latency benchmark — returns round-trip time in milliseconds
export async function recoverSttApiKey(provider: string): Promise<string | null> {
  return invoke('recover_stt_api_key', { provider })
}

export async function benchSttConnection(apiKey: string, provider: string): Promise<number> {
  return invoke('bench_stt_connection', { apiKey, provider })
}

export async function benchLlmConnection(
  apiKey: string,
  provider: string,
  baseUrl: string,
  model: string,
): Promise<number> {
  return invoke('bench_llm_connection', { apiKey, provider, baseUrl, model })
}

// LLM models
export async function fetchLlmModels(apiKey: string, baseUrl: string): Promise<string[]> {
  return invoke('fetch_llm_models', { apiKey, baseUrl })
}

// Hotkey
export async function updateHotkey(hotkey: string): Promise<void> {
  return invoke('update_hotkey', { hotkey })
}

export async function pauseHotkey(): Promise<void> {
  return invoke('pause_hotkey')
}

export async function resumeHotkey(): Promise<void> {
  return invoke('resume_hotkey')
}

// History
export async function getHistory(
  limit: number,
  offset: number,
  startDate?: string | null,
  endDate?: string | null,
): Promise<HistoryEntry[]> {
  return invoke('get_history', { limit, offset, startDate, endDate })
}

export async function searchHistory(
  query: string,
  limit = 200,
  startDate?: string | null,
  endDate?: string | null,
): Promise<HistoryEntry[]> {
  return invoke('search_history', { query, limit, startDate, endDate })
}

export async function updateHistoryCorrection(
  id: number,
  correctedText: string | null,
): Promise<void> {
  return invoke('update_history_correction', { id, correctedText })
}

export async function getHistoryStats(): Promise<HistoryStats> {
  return invoke('get_history_stats')
}

export async function clearHistory(): Promise<void> {
  return invoke('clear_history')
}

export async function getCorpusInsights(
  rebuild = false,
  startDate?: string | null,
  endDate?: string | null,
): Promise<CorpusInsights> {
  return invoke('get_corpus_insights', { rebuild, startDate, endDate })
}

export async function searchCorpusArchives(
  query: string,
  startDate?: string | null,
  endDate?: string | null,
  limitPerPeriod = 12,
): Promise<ArchiveSearchResults> {
  return invoke('search_corpus_archives', { query, startDate, endDate, limitPerPeriod })
}

export async function getMemoryCenter(rebuild = false): Promise<MemoryCenter> {
  return invoke('get_memory_center', { rebuild })
}

export async function getVoiceIdentityCenter(): Promise<VoiceIdentityCenter> {
  return invoke('get_voice_identity_center')
}

export async function recordVoiceProfileSample(
  input: VoiceProfileSampleRequest,
): Promise<VoiceProfileCard> {
  return invoke('record_voice_profile_sample', {
    profileId: input.profileId ?? null,
    sampleIndex: input.sampleIndex,
    durationMs: input.durationMs ?? null,
    displayName: input.displayName ?? null,
    syncMode: input.syncMode ?? null,
  })
}

export async function finalizeVoiceProfileEnrollment(profileId: string): Promise<VoiceProfileCard> {
  return invoke('finalize_voice_profile_enrollment', { profileId })
}

export async function setVoiceProfileEnabled(profileId: string, enabled: boolean): Promise<void> {
  return invoke('set_voice_profile_enabled', { profileId, enabled })
}

export async function setVoiceProfileSyncMode(profileId: string, syncMode: string): Promise<void> {
  return invoke('set_voice_profile_sync_mode', { profileId, syncMode })
}

export async function deleteVoiceProfile(profileId: string): Promise<void> {
  return invoke('delete_voice_profile', { profileId })
}

export async function addMemoryEntry(input: UpsertMemoryInput): Promise<void> {
  return invoke('add_memory_entry', { input })
}

export async function deleteMemoryEntry(id: number): Promise<void> {
  return invoke('delete_memory_entry', { id })
}

export async function setMemoryEntryEnabled(id: number, enabled: boolean): Promise<void> {
  return invoke('set_memory_entry_enabled', { id, enabled })
}

// Dictionary
export async function getDictionary(): Promise<DictionaryEntry[]> {
  return invoke('get_dictionary')
}

export async function addDictionaryEntry(
  word: string,
  pronunciation: string | null,
): Promise<void> {
  return invoke('add_dictionary_entry', { word, pronunciation })
}

export async function removeDictionaryEntry(id: number): Promise<void> {
  return invoke('remove_dictionary_entry', { id })
}

// Auto-start
export async function setAutoStart(enabled: boolean): Promise<void> {
  return invoke('set_auto_start', { enabled })
}

// macOS Accessibility permission
export async function checkAccessibilityPermission(): Promise<boolean> {
  return invoke('check_accessibility_permission')
}

export async function requestAccessibilityPermission(): Promise<boolean> {
  return invoke('request_accessibility_permission')
}

// Onboarding persistence via tauri-plugin-store
export async function loadOnboardingCompleted(): Promise<boolean> {
  try {
    const { load } = await import('@tauri-apps/plugin-store')
    const store = await load('settings.json')
    const val = await store.get<boolean>('onboarding_completed')
    return val === true
  } catch {
    return false
  }
}

export async function saveOnboardingCompleted(): Promise<void> {
  try {
    const { load } = await import('@tauri-apps/plugin-store')
    const store = await load('settings.json')
    await store.set('onboarding_completed', true)
  } catch (e) {
    console.error('Failed to persist onboarding state:', e)
  }
}

export interface SttCorrectionSuggestion {
  id: number
  wrong_text: string
  correct_text: string
  source_count: number
  status: string
  created_at: string
  updated_at: string
  last_seen_at: string
}

export async function getSttCorrectionSuggestions(
  minCount = 1,
  limit = 20,
): Promise<SttCorrectionSuggestion[]> {
  return invoke('get_stt_correction_suggestions', { minCount, limit })
}

export async function markSttCorrectionSuggestion(
  id: number,
  status: 'accepted' | 'ignored' | 'pending',
): Promise<void> {
  return invoke('mark_stt_correction_suggestion', { id, status })
}
