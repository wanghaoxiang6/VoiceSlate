use crate::corpus::{
    self, ArchiveSearchResults, CorpusArchive, CorpusInsights, CorpusLearningState,
    CorpusSourceEntry,
};
use crate::memory::{
    self, LearningProfile, MemoryCenter, MemoryDiagnostics, MemoryEntryCard, MemoryOrigin,
    MemorySeed, MemoryState, MemoryType, RuntimeMemoryContext,
};
use crate::voice_identity::{
    self, VoiceEnrollmentStatus, VoiceIdentityCenter, VoiceIdentityDiagnostics, VoiceProfileCard,
    VoiceSampleCapture, VoiceSampleCard, VoiceVerificationResult,
};
use anyhow::Result;
use cang_jie::{CangJieTokenizer, TokenizerOption, CANG_JIE};
use jieba_rs::Jieba;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use tantivy::collector::TopDocs;
use tantivy::query::QueryParser;
use tantivy::schema::{
    IndexRecordOption, NumericOptions, SchemaBuilder, TextFieldIndexing, TextOptions, Value,
};
use tantivy::{doc, Index, TantivyDocument};
use tauri::Manager;
use tauri_plugin_store::StoreExt;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub stt_provider: String,
    pub stt_api_key: String,
    pub stt_language: String,
    pub audio_input_device: String,
    pub tts_provider: String,
    pub tts_api_key: String,
    pub tts_app_id: String,
    pub tts_voice_type: String,
    pub tts_cluster: String,
    pub tts_enabled: bool,
    pub tts_auto_play: bool,
    pub llm_provider: String,
    pub llm_api_key: String,
    pub llm_model: String,
    pub llm_base_url: String,
    pub prompt_mode: String,
    pub prompt_role: String,
    pub polish_enabled: bool,
    pub translate_enabled: bool,
    pub target_lang: String,
    pub hotkey: String,
    pub translate_hotkey: String,
    pub prompt_hotkey: String,
    pub ask_hotkey: String,
    pub screenshot_hotkey: String,
    pub stop_hotkey: String,
    pub hotkey_mode: String,
    pub output_mode: String,
    pub selected_text_enabled: bool,
    pub auto_intent_enabled: bool,
    pub long_term_memory_enabled: bool,
    pub project_memory_enabled: bool,
    pub ai_memory_summary_enabled: bool,
    pub voice_identity_enabled: bool,
    pub voice_sync_mode: String,
    pub theme: String,
    pub auto_start: bool,
    pub close_to_tray: bool,
    pub start_minimized: bool,
    pub max_recording_seconds: u32,
    pub ui_language: String,
    pub capsule_auto_hide: bool,
    pub stt_correction_enabled: bool,
    pub stt_corrections: Vec<SttCorrection>,
    pub voice_profile_enabled: bool,
    pub voice_profile_inbox_dir: String,
    pub voice_profile_min_duration_seconds: f32,
    pub voice_profile_min_quality_score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SttCorrection {
    pub from: String,
    pub to: String,
    pub enabled: bool,
}

impl Default for SttCorrection {
    fn default() -> Self {
        Self {
            from: String::new(),
            to: String::new(),
            enabled: true,
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            stt_provider: "cloud-opus".to_string(),
            stt_api_key: String::new(),
            stt_language: "multi".to_string(),
            audio_input_device: String::new(),
            tts_provider: "volcengine".to_string(),
            tts_api_key: String::new(),
            tts_app_id: String::new(),
            tts_voice_type: "zh_female_vv_uranus_bigtts".to_string(),
            tts_cluster: "volcano_tts".to_string(),
            tts_enabled: true,
            tts_auto_play: true,
            llm_provider: "deepseek".to_string(),
            llm_api_key: String::new(),
            llm_model: "deepseek-v4-flash".to_string(),
            llm_base_url: "https://api.deepseek.com/v1".to_string(),
            prompt_mode: "direct".to_string(),
            prompt_role: "default".to_string(),
            polish_enabled: true,
            translate_enabled: false,
            target_lang: "en".to_string(),
            #[cfg(target_os = "macos")]
            hotkey: "Alt+/".to_string(),
            #[cfg(not(target_os = "macos"))]
            hotkey: "AltRight".to_string(),
            #[cfg(target_os = "macos")]
            translate_hotkey: "Alt+1".to_string(),
            #[cfg(not(target_os = "macos"))]
            translate_hotkey: "Ctrl+Shift+1".to_string(),
            #[cfg(target_os = "macos")]
            prompt_hotkey: "Alt+2".to_string(),
            #[cfg(not(target_os = "macos"))]
            prompt_hotkey: "Ctrl+Shift+2".to_string(),
            #[cfg(target_os = "macos")]
            ask_hotkey: "Alt+3".to_string(),
            #[cfg(not(target_os = "macos"))]
            ask_hotkey: "Ctrl+Shift+3".to_string(),
            #[cfg(target_os = "macos")]
            screenshot_hotkey: "Alt+4".to_string(),
            #[cfg(not(target_os = "macos"))]
            screenshot_hotkey: "Ctrl+Shift+4".to_string(),
            #[cfg(target_os = "macos")]
            stop_hotkey: "Alt+/".to_string(),
            #[cfg(not(target_os = "macos"))]
            stop_hotkey: "AltRight".to_string(),
            #[cfg(target_os = "macos")]
            hotkey_mode: "hold".to_string(),
            #[cfg(not(target_os = "macos"))]
            hotkey_mode: "toggle".to_string(),
            output_mode: "keyboard".to_string(),
            selected_text_enabled: false,
            auto_intent_enabled: false,
            long_term_memory_enabled: true,
            project_memory_enabled: true,
            ai_memory_summary_enabled: true,
            voice_identity_enabled: true,
            voice_sync_mode: "local_only".to_string(),
            theme: "system".to_string(),
            auto_start: false,
            close_to_tray: true,
            start_minimized: false,
            max_recording_seconds: 180,
            ui_language: "zh".to_string(),
            capsule_auto_hide: false,
            stt_correction_enabled: false,
            stt_corrections: Vec::new(),
            voice_profile_enabled: false,
            voice_profile_inbox_dir: String::new(),
            voice_profile_min_duration_seconds: 3.0,
            voice_profile_min_quality_score: 0.65,
        }
    }
}

// ─── ConfigManager (tauri-plugin-store backed) ───

pub struct ConfigManager {
    app_handle: tauri::AppHandle,
    cache: Mutex<Option<AppConfig>>,
}

impl ConfigManager {
    pub fn new(app_handle: tauri::AppHandle) -> Self {
        Self {
            app_handle,
            cache: Mutex::new(None),
        }
    }

    pub async fn load(&self) -> Result<AppConfig> {
        if let Some(config) = self.cache.lock().unwrap_or_else(|e| e.into_inner()).clone() {
            return Ok(config);
        }

        let mut config = match self.app_handle.store("settings.json") {
            Ok(store) => match store.get("app_config") {
                Some(val) => config_from_store_value(val.clone()).unwrap_or_default(),
                None => AppConfig::default(),
            },
            Err(_) => AppConfig::default(),
        };

        if config_needs_legacy_migration(&config) {
            for legacy in self.load_legacy_configs() {
                if let Some(merged) = merge_legacy_config(&config, &legacy) {
                    config = merged;
                    let _ = self.save(&config).await;
                }

                if !config_needs_legacy_migration(&config) {
                    break;
                }
            }
        }

        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(config.clone());
        Ok(config)
    }

    pub async fn save(&self, config: &AppConfig) -> Result<()> {
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(config.clone());

        let store = self
            .app_handle
            .store("settings.json")
            .map_err(|e| anyhow::anyhow!("Failed to open store: {}", e))?;
        let val = serde_json::to_value(config)?;
        store.set("app_config", val);
        store.save().map_err(|e| anyhow::anyhow!("{}", e))?;

        Ok(())
    }

    fn load_legacy_configs(&self) -> Vec<AppConfig> {
        let app_data_dir = match self.app_handle.path().app_data_dir() {
            Ok(value) => value,
            Err(_) => return Vec::new(),
        };
        let parent = match app_data_dir.parent() {
            Some(value) => value,
            None => return Vec::new(),
        };
        let mut legacy_paths = Vec::new();

        if let Ok(entries) = std::fs::read_dir(&app_data_dir) {
            let mut backups = entries
                .filter_map(|entry| entry.ok().map(|entry| entry.path()))
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .map(|name| name.starts_with("settings.backup") && name.ends_with(".json"))
                        .unwrap_or(false)
                })
                .collect::<Vec<_>>();
            backups.sort_by(|a, b| {
                let a_modified = a.metadata().and_then(|m| m.modified()).ok();
                let b_modified = b.metadata().and_then(|m| m.modified()).ok();
                b_modified.cmp(&a_modified)
            });
            legacy_paths.extend(backups);
        }

        for folder in [
            "com.voiceslate.app",
            "com.opentypeless.app",
            "com.voiceslate.childtest",
        ] {
            legacy_paths.push(parent.join(folder).join("settings.json"));
        }

        legacy_paths
            .into_iter()
            .filter_map(|legacy_path| {
                let contents = std::fs::read_to_string(legacy_path).ok()?;
                let normalized = contents.trim_start_matches('\u{feff}');
                let json: serde_json::Value = serde_json::from_str(normalized).ok()?;
                serde_json::from_value::<AppConfig>(json.get("app_config")?.clone()).ok()
            })
            .collect()
    }

    pub async fn resolve_stt_api_key(&self, provider: &str, candidate: &str) -> Option<String> {
        if matches!(provider, "local-whisper" | "cloud-opus" | "cloud") {
            return None;
        }

        if stt_key_is_real(candidate) {
            return Some(candidate.trim().to_string());
        }

        if let Ok(current) = self.load().await {
            if stt_provider_key_is_compatible(provider, &current.stt_provider)
                && stt_key_is_real(&current.stt_api_key)
            {
                return Some(current.stt_api_key.trim().to_string());
            }
        }

        self.load_legacy_configs()
            .into_iter()
            .find(|legacy| {
                legacy_has_cloud_stt(legacy)
                    && stt_provider_key_is_compatible(provider, &legacy.stt_provider)
            })
            .map(|legacy| legacy.stt_api_key.trim().to_string())
    }
}

fn config_from_store_value(value: serde_json::Value) -> Option<AppConfig> {
    let defaults = serde_json::to_value(AppConfig::default()).ok()?;
    let default_object = defaults.as_object()?;
    let mut merged_object = default_object.clone();

    let Some(object) = value.as_object() else {
        tracing::warn!(
            "settings.json app_config was not an object; falling back to normalized defaults"
        );
        let mut config =
            serde_json::from_value::<AppConfig>(serde_json::Value::Object(merged_object)).ok()?;
        normalize_loaded_config(&mut config);
        return Some(config);
    };

    for (key, default_value) in default_object {
        match object.get(key) {
            Some(candidate) if json_value_compatible(default_value, candidate) => {
                merged_object.insert(key.clone(), candidate.clone());
            }
            Some(_) => {
                tracing::warn!("settings.json field '{}' had an incompatible type; using default value for this field", key);
            }
            None => {
                merged_object.insert(key.clone(), default_value.clone());
            }
        }
    }

    // 主分支的旧设置只有一个录音键，升级后同一个按键仍能停止录音。
    if !object.contains_key("stop_hotkey") {
        if let Some(key) = object.get("hotkey").and_then(|key| key.as_str()) {
            merged_object.insert("stop_hotkey".to_owned(), key.into());
        }
    }
    let mut config =
        serde_json::from_value::<AppConfig>(serde_json::Value::Object(merged_object)).ok()?;
    normalize_loaded_config(&mut config);
    Some(config)
}

fn json_value_compatible(expected: &serde_json::Value, candidate: &serde_json::Value) -> bool {
    std::mem::discriminant(expected) == std::mem::discriminant(candidate)
}

fn normalize_loaded_config(config: &mut AppConfig) {
    let defaults = AppConfig::default();

    if config.stt_provider.trim().is_empty() {
        config.stt_provider = defaults.stt_provider;
    }
    if config.stt_language.trim().is_empty() {
        config.stt_language = defaults.stt_language;
    }
    if config.llm_provider.trim().is_empty() {
        config.llm_provider = defaults.llm_provider;
    }
    if config.llm_model.trim().is_empty() {
        config.llm_model = defaults.llm_model;
    }
    if config.llm_base_url.trim().is_empty() {
        config.llm_base_url = defaults.llm_base_url;
    }
    if config.prompt_mode.trim().is_empty() {
        config.prompt_mode = defaults.prompt_mode;
    }
    if config.prompt_role.trim().is_empty() {
        config.prompt_role = defaults.prompt_role;
    }
    if config.target_lang.trim().is_empty() {
        config.target_lang = defaults.target_lang;
    }
    if config.hotkey.trim().is_empty() {
        config.hotkey = defaults.hotkey;
    }
    if config.translate_hotkey.trim().is_empty() {
        config.translate_hotkey = defaults.translate_hotkey;
    }
    if config.prompt_hotkey.trim().is_empty() {
        config.prompt_hotkey = defaults.prompt_hotkey;
    }
    if config.ask_hotkey.trim().is_empty() {
        config.ask_hotkey = defaults.ask_hotkey;
    }
    if config.screenshot_hotkey.trim().is_empty() {
        config.screenshot_hotkey = defaults.screenshot_hotkey;
    }
    if config.stop_hotkey.trim().is_empty() {
        config.stop_hotkey = defaults.stop_hotkey;
    }
    if !matches!(config.hotkey_mode.trim(), "hold" | "toggle") {
        config.hotkey_mode = defaults.hotkey_mode;
    }
    if !matches!(config.output_mode.trim(), "keyboard" | "clipboard") {
        config.output_mode = defaults.output_mode;
    }
    if config.theme.trim().is_empty() {
        config.theme = defaults.theme;
    }
    if config.voice_sync_mode.trim().is_empty() {
        config.voice_sync_mode = defaults.voice_sync_mode;
    }
    if config.ui_language.trim().is_empty() {
        config.ui_language = defaults.ui_language;
    }
    if config.max_recording_seconds == 0 {
        config.max_recording_seconds = defaults.max_recording_seconds;
    }
}

fn config_needs_legacy_migration(config: &AppConfig) -> bool {
    let missing_llm = config.llm_api_key.trim().is_empty();
    let placeholder_stt = config.stt_api_key.trim().eq("local-whisper");
    let needs_stt_key = !matches!(
        config.stt_provider.as_str(),
        "local-whisper" | "cloud-opus" | "cloud"
    );
    let missing_stt = needs_stt_key && (config.stt_api_key.trim().is_empty() || placeholder_stt);
    let default_local_stt = config.stt_provider == "local-whisper" && placeholder_stt;
    let missing_device = config.audio_input_device.trim().is_empty();

    missing_llm || missing_stt || default_local_stt || missing_device
}

fn stt_key_is_real(key: &str) -> bool {
    let trimmed = key.trim();
    !trimmed.is_empty() && trimmed != "local-whisper"
}

fn legacy_has_cloud_stt(config: &AppConfig) -> bool {
    config.stt_provider != "local-whisper"
        && config.stt_provider != "cloud"
        && stt_key_is_real(&config.stt_api_key)
}

fn stt_provider_key_is_compatible(requested: &str, stored: &str) -> bool {
    requested == stored
        || (requested.starts_with("volcengine-") && stored.starts_with("volcengine-"))
}

fn merge_legacy_config(current: &AppConfig, legacy: &AppConfig) -> Option<AppConfig> {
    let mut merged = current.clone();
    let mut changed = false;

    let legacy_has_llm = !legacy.llm_api_key.trim().is_empty();
    let current_has_llm = !current.llm_api_key.trim().is_empty();
    if legacy_has_llm && !current_has_llm {
        merged.llm_provider = legacy.llm_provider.clone();
        merged.llm_api_key = legacy.llm_api_key.clone();
        merged.llm_model = legacy.llm_model.clone();
        merged.llm_base_url = legacy.llm_base_url.clone();
        changed = true;
    }

    let current_has_cloud_stt = legacy_has_cloud_stt(current);
    let current_wants_cloud_stt =
        current.stt_provider != "local-whisper" && current.stt_provider != "cloud";
    let current_has_default_local_stt =
        current.stt_provider == "local-whisper" && current.stt_api_key.trim() == "local-whisper";
    if legacy_has_cloud_stt(legacy)
        && (current_wants_cloud_stt || current_has_default_local_stt)
        && !current_has_cloud_stt
        && (current_has_default_local_stt
            || stt_provider_key_is_compatible(&current.stt_provider, &legacy.stt_provider))
    {
        if current_has_default_local_stt {
            merged.stt_provider = legacy.stt_provider.clone();
        }
        merged.stt_api_key = legacy.stt_api_key.clone();
        merged.stt_language = legacy.stt_language.clone();
        changed = true;
    }

    if merged.audio_input_device.trim().is_empty() && !legacy.audio_input_device.trim().is_empty() {
        merged.audio_input_device = legacy.audio_input_device.clone();
        changed = true;
    }

    let defaults = AppConfig::default();
    if merged.hotkey == defaults.hotkey && legacy.hotkey != defaults.hotkey {
        merged.hotkey = legacy.hotkey.clone();
        changed = true;
    }

    changed.then_some(merged)
}

// ─── HistoryStore (SQLite backed) ───

pub mod growth;
const CORPUS_STATE_KEY: &str = "default";
const MEMORY_STATE_KEY: &str = "default";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub created_at: String,
    pub app_name: String,
    pub app_type: String,
    pub raw_text: String,
    pub polished_text: String,
    pub corrected_text: Option<String>,
    pub corrected_at: Option<String>,
    pub language: Option<String>,
    pub duration_ms: Option<i64>,
    pub stt_provider: Option<String>,
    pub llm_provider: Option<String>,
    pub prompt_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HistoryStats {
    pub total_entries: i64,
    pub total_duration_ms: i64,
    pub total_characters: i64,
    pub estimated_saved_ms: i64,
    pub average_chars_per_minute: f64,
    pub month_entries: i64,
    pub month_duration_ms: i64,
    pub month_characters: i64,
    pub month_llm_input_tokens: i64,
    pub month_llm_output_tokens: i64,
    pub month_stt_cost_cny: f64,
    pub month_llm_cost_usd: f64,
    pub total_llm_input_tokens: i64,
    pub total_llm_output_tokens: i64,
    pub total_stt_cost_cny: f64,
    pub total_llm_cost_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertMemoryInput {
    pub memory_type: MemoryType,
    pub source: String,
    pub summary: String,
    pub tags: Vec<String>,
    pub confidence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SttCorrectionSuggestion {
    pub id: i64,
    pub wrong_text: String,
    pub correct_text: String,
    pub source_count: i64,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
    pub last_seen_at: String,
}

pub struct HistoryStore {
    path: PathBuf,
    conn: Mutex<Connection>,
}

impl HistoryStore {
    pub fn new(db_path: PathBuf) -> Result<Self> {
        let conn = Connection::open(&db_path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL;")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                created_at TEXT NOT NULL,
                app_name TEXT NOT NULL DEFAULT '',
                app_type TEXT NOT NULL DEFAULT '',
                raw_text TEXT NOT NULL DEFAULT '',
                polished_text TEXT NOT NULL DEFAULT '',
                corrected_text TEXT,
                corrected_at TEXT,
                language TEXT,
                duration_ms INTEGER,
                stt_provider TEXT,
                llm_provider TEXT,
                prompt_mode TEXT,
                account_user_id TEXT,
                learning_eligible INTEGER NOT NULL DEFAULT 1,
                voice_match_status TEXT
            );
            CREATE TABLE IF NOT EXISTS corpus_learning_state (
                state_key TEXT PRIMARY KEY,
                state_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS memory_entries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                stable_key TEXT NOT NULL UNIQUE,
                memory_type TEXT NOT NULL,
                source TEXT NOT NULL,
                summary TEXT NOT NULL,
                tags_json TEXT NOT NULL,
                confidence REAL NOT NULL,
                created_at TEXT NOT NULL,
                last_used_at TEXT,
                enabled INTEGER NOT NULL DEFAULT 1,
                origin TEXT NOT NULL DEFAULT 'local',
                account_user_id TEXT
            );
            CREATE TABLE IF NOT EXISTS memory_learning_state (
                state_key TEXT PRIMARY KEY,
                state_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS voice_profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                profile_id TEXT NOT NULL UNIQUE,
                account_user_id TEXT,
                display_name TEXT NOT NULL,
                is_primary INTEGER NOT NULL DEFAULT 1,
                enabled INTEGER NOT NULL DEFAULT 1,
                sync_mode TEXT NOT NULL DEFAULT 'local_only',
                sample_count INTEGER NOT NULL DEFAULT 0,
                enrollment_status TEXT NOT NULL DEFAULT 'draft',
                threshold REAL NOT NULL DEFAULT 0.72,
                embedding_path TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                last_verified_at TEXT,
                last_verification_score REAL
            );
            CREATE TABLE IF NOT EXISTS voice_samples (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                profile_id TEXT NOT NULL,
                sample_index INTEGER NOT NULL,
                file_path TEXT NOT NULL,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                quality_score REAL NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                UNIQUE(profile_id, sample_index)
            );",
        )?;
        ensure_history_column(&conn, "corrected_text", "TEXT")?;
        ensure_history_column(&conn, "corrected_at", "TEXT")?;
        ensure_history_column(&conn, "stt_provider", "TEXT")?;
        ensure_history_column(&conn, "llm_provider", "TEXT")?;
        ensure_history_column(&conn, "prompt_mode", "TEXT")?;
        ensure_history_column(&conn, "account_user_id", "TEXT")?;
        ensure_history_column(&conn, "learning_eligible", "INTEGER NOT NULL DEFAULT 1")?;
        ensure_history_column(&conn, "voice_match_status", "TEXT")?;
        ensure_memory_entries_column(&conn, "account_user_id", "TEXT")?;
        growth::init(&conn)?;
        // 从当前使用者仍保留的原记录生成建议，删除记录后不再显示对应内容。
        ensure_history_column(&conn, "stt_review", "TEXT")?;
        // 旧库的待确认项只关联到仍在的同一条历史，已忽略的修改不重新提醒。
        if conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='stt_correction_suggestions')", [], |row| row.get::<_, bool>(0))? {
            conn.execute_batch("UPDATE history SET stt_review='pending'
                WHERE corrected_text IS NOT NULL AND stt_review IS NULL AND account_user_id IS NULL
                AND EXISTS(SELECT 1 FROM stt_correction_suggestions s WHERE s.status='pending'
                    AND s.correct_text=history.corrected_text
                    AND s.wrong_text IN (trim(history.raw_text),trim(history.polished_text)));")?;
        }
        conn.execute_batch(
            "CREATE TEMP VIEW review_candidates AS
            SELECT id, CASE WHEN trim(polished_text) != '' AND trim(polished_text) != corrected_text
                THEN trim(polished_text) ELSE trim(raw_text) END AS wrong_text,
                corrected_text AS correct_text, corrected_at, stt_review
            FROM eligible WHERE corrected_text IS NOT NULL AND corrected_at IS NOT NULL;",
        )?;
        Ok(Self {
            path: db_path,
            conn: Mutex::new(conn),
        })
    }

    pub async fn add(&self, entry: HistoryEntry) -> Result<()> {
        self.add_with_learning_metadata(entry, None, true, None)
            .await
    }

    pub async fn add_with_learning_metadata(
        &self,
        entry: HistoryEntry,
        account_user_id: Option<&str>,
        learning_eligible: bool,
        voice_match_status: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        if !growth::matches_user(&conn, account_user_id)? {
            anyhow::bail!("使用者已切换，本次没有保存");
        }
        let Some(participate) = growth::participation(&conn, &entry.app_name, learning_eligible)?
        else {
            return Ok(());
        };
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO history (
                created_at,
                app_name,
                app_type,
                raw_text,
                polished_text,
                corrected_text,
                corrected_at,
                language,
                duration_ms,
                stt_provider,
                llm_provider,
                prompt_mode,
                account_user_id,
                learning_eligible,
                voice_match_status,growth_uid,growth_scope
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            rusqlite::params![
                entry.created_at,
                entry.app_name,
                entry.app_type,
                entry.raw_text,
                entry.polished_text,
                entry.corrected_text,
                entry.corrected_at,
                entry.language,
                entry.duration_ms,
                entry.stt_provider,
                entry.llm_provider,
                entry.prompt_mode,
                account_user_id,
                if learning_eligible { 1 } else { 0 },
                voice_match_status,
                uuid::Uuid::new_v4().to_string(),
                participate,
            ],
        )?;

        growth::dirty(&tx)?;
        tx.commit()?;
        Ok(())
    }

    pub async fn list(&self, limit: u32, offset: u32) -> Result<Vec<HistoryEntry>> {
        self.list_filtered(limit, offset, None, None).await
    }

    pub async fn list_filtered(
        &self,
        limit: u32,
        offset: u32,
        start_date: Option<&str>,
        end_date: Option<&str>,
    ) -> Result<Vec<HistoryEntry>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        fetch_history_rows(&conn,"SELECT id,created_at,app_name,app_type,raw_text,polished_text,corrected_text,corrected_at,language,duration_ms,stt_provider,llm_provider,prompt_mode FROM mine
         WHERE (?1 IS NULL OR substr(created_at,1,10)>=?1) AND (?2 IS NULL OR substr(created_at,1,10)<=?2)
         ORDER BY id DESC LIMIT ?3 OFFSET ?4",rusqlite::params![start_date,end_date,limit,offset])
    }

    pub async fn search(
        &self,
        query: &str,
        limit: u32,
        start_date: Option<&str>,
        end_date: Option<&str>,
    ) -> Result<Vec<HistoryEntry>> {
        let q = query.trim();
        if q.is_empty() {
            return self.list_filtered(limit, 0, start_date, end_date).await;
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let sql="SELECT id,created_at,app_name,app_type,raw_text,polished_text,corrected_text,corrected_at,language,duration_ms,stt_provider,llm_provider,prompt_mode FROM mine
        WHERE (?1 IS NULL OR substr(created_at,1,10)>=?1) AND (?2 IS NULL OR substr(created_at,1,10)<=?2)";
        let rows=fetch_history_rows(&conn,&format!("{sql} AND instr(lower(raw_text||char(10)||polished_text||char(10)||coalesce(corrected_text,'')||char(10)||app_name),lower(?3))>0 ORDER BY id DESC LIMIT ?4"),rusqlite::params![start_date,end_date,q,limit])?;
        if !rows.is_empty() {
            return Ok(rows);
        }
        let all = fetch_history_rows(
            &conn,
            &format!("{sql} ORDER BY id DESC"),
            rusqlite::params![start_date, end_date],
        )?;
        drop(conn);
        search_history_entries(&all, q, limit as usize)
    }

    pub async fn update_correction(&self, id: i64, corrected_text: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.unchecked_transaction()?;
        let normalized = corrected_text
            .map(str::trim)
            .filter(|text| !text.is_empty());

        if let Some(text) = normalized {
            let corrected_at = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
            tx.execute(
                "UPDATE history SET corrected_text = ?1, corrected_at = ?2, stt_review = 'pending' WHERE id = ?3 AND id IN (SELECT id FROM mine)",
                rusqlite::params![text, corrected_at, id],
            )?;
        } else {
            tx.execute(
                "UPDATE history SET corrected_text = NULL, corrected_at = NULL, stt_review = NULL WHERE id = ?1 AND id IN (SELECT id FROM mine)",
                rusqlite::params![id],
            )?;
        }

        growth::invalidate(&tx)?;
        tx.commit()?;
        Ok(())
    }

    pub async fn list_stt_correction_suggestions(
        &self,
        min_count: i64,
        limit: u32,
    ) -> Result<Vec<SttCorrectionSuggestion>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT max(id), wrong_text, correct_text, count(*), 'pending',
                    min(corrected_at), max(corrected_at), max(corrected_at)
             FROM review_candidates
             WHERE stt_review='pending' AND wrong_text != correct_text
             AND length(wrong_text) BETWEEN 1 AND 800 AND length(correct_text) BETWEEN 1 AND 800
             GROUP BY wrong_text, correct_text HAVING count(*) >= ?1
             ORDER BY count(*) DESC, max(corrected_at) DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(rusqlite::params![min_count.max(1), limit], |row| {
            Ok(SttCorrectionSuggestion {
                id: row.get(0)?,
                wrong_text: row.get(1)?,
                correct_text: row.get(2)?,
                source_count: row.get(3)?,
                status: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
                last_seen_at: row.get(7)?,
            })
        })?;
        let mut suggestions = Vec::new();
        for row in rows {
            suggestions.push(row?);
        }
        Ok(suggestions)
    }

    pub async fn mark_stt_correction_suggestion(&self, id: i64, status: &str) -> Result<()> {
        let normalized = match status {
            "accepted" | "ignored" | "pending" => status,
            _ => "ignored",
        };
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE history SET stt_review=?1 WHERE id IN (
                SELECT a.id FROM review_candidates a JOIN review_candidates b
                ON a.wrong_text=b.wrong_text AND a.correct_text=b.correct_text
                WHERE b.id=?2 AND a.stt_review='pending')",
            rusqlite::params![normalized, id],
        )?;
        Ok(())
    }

    pub async fn stats(&self) -> Result<HistoryStats> {
        const TYPING_CHARS_PER_MINUTE: f64 = 75.0;

        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let who = growth::owner(&conn)?;
        drop(conn);
        let conn =
            Connection::open_with_flags(&self.path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut stmt = conn.prepare(
            "SELECT raw_text, polished_text, corrected_text, duration_ms, created_at, stt_provider, llm_provider, prompt_mode FROM history WHERE account_user_id IS ?1",
        )?;
        let rows = stmt.query_map([who.strip_prefix("u:")], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, Option<String>>(7)?,
            ))
        })?;

        let mut stats = HistoryStats::default();
        let current_month = chrono::Local::now().format("%Y-%m").to_string();
        for row in rows {
            let (
                raw_text,
                polished_text,
                corrected_text,
                duration_ms,
                created_at,
                stt_provider,
                llm_provider,
                prompt_mode,
            ) = row?;
            let display_text = corrected_text
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| polished_text.clone());
            let input_tokens = estimate_llm_tokens(&raw_text)
                + prompt_overhead_tokens(&llm_provider, &prompt_mode);
            let fallback_text = if display_text.trim().is_empty() {
                raw_text
            } else {
                display_text
            };

            stats.total_entries += 1;
            stats.total_duration_ms += duration_ms.unwrap_or(0);
            let char_count = fallback_text
                .chars()
                .filter(|ch| !ch.is_whitespace())
                .count() as i64;
            stats.total_characters += char_count;

            let output_tokens = estimate_llm_tokens(&fallback_text);
            let stt_cost_cny = estimate_stt_cost_cny(duration_ms.unwrap_or(0), &stt_provider);
            let llm_cost_usd = estimate_llm_cost_usd(input_tokens, output_tokens, &llm_provider);

            stats.total_llm_input_tokens += input_tokens;
            stats.total_llm_output_tokens += output_tokens;
            stats.total_stt_cost_cny += stt_cost_cny;
            stats.total_llm_cost_usd += llm_cost_usd;

            if created_at.starts_with(&current_month) {
                stats.month_entries += 1;
                stats.month_duration_ms += duration_ms.unwrap_or(0);
                stats.month_characters += char_count;
                stats.month_llm_input_tokens += input_tokens;
                stats.month_llm_output_tokens += output_tokens;
                stats.month_stt_cost_cny += stt_cost_cny;
                stats.month_llm_cost_usd += llm_cost_usd;
            }
        }

        if stats.total_duration_ms > 0 {
            stats.average_chars_per_minute =
                stats.total_characters as f64 / (stats.total_duration_ms as f64 / 60_000.0);
        }

        let estimated_typing_ms =
            (stats.total_characters as f64 / TYPING_CHARS_PER_MINUTE * 60_000.0).round() as i64;
        stats.estimated_saved_ms = (estimated_typing_ms - stats.total_duration_ms).max(0);

        Ok(stats)
    }

    pub async fn clear(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        growth::clear(&conn)
    }

    pub async fn get_corpus_insights(
        &self,
        rebuild: bool,
        start_date: Option<&str>,
        end_date: Option<&str>,
    ) -> Result<CorpusInsights> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let me = growth::owner(&conn)?;
        let has_range = start_date
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_some()
            || end_date
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .is_some();

        if has_range {
            let all_entries = fetch_history_entries(&conn, None)?;
            drop(conn);
            let filtered = corpus::filtered_entries(&all_entries, start_date, end_date);
            return Ok(corpus::insights_from_entries(&filtered));
        }

        let all_entries = fetch_history_entries(&conn, None)?;
        let snapshot = history_snapshot(&conn)?;
        let mut state = load_corpus_state(&conn)?.unwrap_or_default();

        let should_rebuild = rebuild
            || state.last_processed_id == 0
            || state.source_entry_count == 0
            || snapshot.entry_count == 0
            || snapshot.oldest_id != state.source_oldest_id
            || snapshot.last_correction_at != state.source_last_correction_at
            || snapshot.entry_count < state.source_entry_count
            || snapshot.latest_id < state.source_latest_id;

        drop(conn);
        if snapshot.entry_count == 0 {
            state = CorpusLearningState::default();
        } else if should_rebuild {
            state = CorpusLearningState::default();
            state.ingest_entries(&all_entries);
        } else if snapshot.latest_id > state.last_processed_id {
            let entries: Vec<_> = all_entries
                .iter()
                .filter(|v| v.id > state.last_processed_id)
                .cloned()
                .collect();
            if !entries.is_empty() {
                state.ingest_entries(&entries);
            }
        }

        state.source_oldest_id = snapshot.oldest_id;
        state.source_latest_id = snapshot.latest_id;
        state.source_entry_count = snapshot.entry_count;
        state.source_last_correction_at = snapshot.last_correction_at.clone();
        state.total_entries = snapshot.entry_count;
        state.last_refreshed_at = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();

        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let check = history_snapshot(&conn)?;
        anyhow::ensure!(
            me == growth::owner(&conn)?
                && snapshot.latest_id == check.latest_id
                && snapshot.entry_count == check.entry_count
                && snapshot.last_correction_at == check.last_correction_at,
            "记录已更新，请重新打开分析"
        );
        save_corpus_state(&conn, &state)?;
        drop(conn);
        Ok(crate::corpus::enrich_insights_with_entries(
            state.to_insights(),
            &all_entries,
        ))
    }

    pub async fn search_corpus_archives(
        &self,
        query: &str,
        start_date: Option<&str>,
        end_date: Option<&str>,
        limit_per_period: usize,
    ) -> Result<ArchiveSearchResults> {
        let trimmed = query.trim();
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let all_entries = fetch_history_entries(&conn, None)?;
        drop(conn);
        let filtered = corpus::filtered_entries(&all_entries, start_date, end_date);
        let archives = corpus::archives_for_entries(&filtered, 120, 52);
        let daily_archives = archives.daily;
        let weekly_archives = archives.weekly;

        if trimmed.is_empty() {
            return Ok(ArchiveSearchResults {
                daily: daily_archives.into_iter().take(limit_per_period).collect(),
                weekly: weekly_archives.into_iter().take(limit_per_period).collect(),
            });
        }

        Ok(ArchiveSearchResults {
            daily: search_archives(&daily_archives, trimmed, limit_per_period)?,
            weekly: search_archives(&weekly_archives, trimmed, limit_per_period)?,
        })
    }

    pub async fn get_voice_identity_center(
        &self,
        account_user_id: Option<&str>,
        voice_identity_enabled: bool,
        sync_mode: &str,
        can_use_cloud_sync: bool,
    ) -> Result<VoiceIdentityCenter> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let profiles = load_voice_profiles(&conn, account_user_id)?;
        let state = load_memory_state(&conn)?.unwrap_or_default();
        let active_profile_id = profiles
            .iter()
            .find(|profile| profile.enabled && profile.enrollment_status == "ready")
            .map(|profile| profile.profile_id.clone());

        Ok(VoiceIdentityCenter {
            enabled: voice_identity_enabled,
            sync_mode: sync_mode.to_string(),
            free_profile_limit: 1,
            can_use_cloud_sync,
            profiles,
            diagnostics: VoiceIdentityDiagnostics {
                engine: "resemblyzer_sidecar".to_string(),
                service_status: if state.last_voice_verification_status.trim().is_empty() {
                    "unknown".to_string()
                } else {
                    state.last_voice_verification_status.clone()
                },
                service_message: state.last_voice_verification_message.clone(),
                last_verification_status: state.last_voice_verification_status,
                last_verification_score: state.last_voice_verification_score,
                last_verification_at: state.last_voice_verification_at,
                active_profile_id,
            },
        })
    }

    pub async fn create_or_get_voice_profile(
        &self,
        account_user_id: Option<&str>,
        display_name: &str,
        sync_mode: &str,
    ) -> Result<VoiceProfileCard> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = load_primary_voice_profile(&conn, account_user_id)? {
            return Ok(existing);
        }

        let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        let profile_id = voice_identity::new_profile_id();
        conn.execute(
            "INSERT INTO voice_profiles (
                profile_id,
                account_user_id,
                display_name,
                is_primary,
                enabled,
                sync_mode,
                sample_count,
                enrollment_status,
                threshold,
                embedding_path,
                created_at,
                updated_at
            ) VALUES (?1, ?2, ?3, 1, 1, ?4, 0, 'draft', ?5, '', ?6, ?6)",
            rusqlite::params![
                profile_id,
                account_user_id,
                display_name,
                voice_identity::normalize_sync_mode(sync_mode),
                voice_identity::default_match_threshold(),
                now,
            ],
        )?;
        load_primary_voice_profile(&conn, account_user_id)?
            .ok_or_else(|| anyhow::anyhow!("Failed to load created voice profile"))
    }

    pub async fn save_voice_profile_sample(
        &self,
        profile_id: &str,
        capture: &VoiceSampleCapture,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO voice_samples (
                profile_id,
                sample_index,
                file_path,
                duration_ms,
                quality_score,
                created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(profile_id, sample_index) DO UPDATE SET
                file_path = excluded.file_path,
                duration_ms = excluded.duration_ms,
                quality_score = excluded.quality_score,
                created_at = excluded.created_at",
            rusqlite::params![
                profile_id,
                i64::from(capture.sample_index),
                capture.file_path,
                i64::from(capture.duration_ms),
                capture.quality_score,
                capture.created_at,
            ],
        )?;
        refresh_voice_profile_sample_count(&conn, profile_id)?;
        Ok(())
    }

    pub async fn finalize_voice_profile(
        &self,
        profile_id: &str,
        embedding_path: &str,
        status: VoiceEnrollmentStatus,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE voice_profiles
             SET embedding_path = ?1,
                 enrollment_status = ?2,
                 updated_at = ?3
             WHERE profile_id = ?4",
            rusqlite::params![
                embedding_path,
                status.as_str(),
                chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
                profile_id,
            ],
        )?;
        Ok(())
    }

    pub async fn set_voice_profile_enabled(&self, profile_id: &str, enabled: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE voice_profiles SET enabled = ?1, updated_at = ?2 WHERE profile_id = ?3",
            rusqlite::params![
                if enabled { 1 } else { 0 },
                chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
                profile_id,
            ],
        )?;
        Ok(())
    }

    pub async fn set_voice_profile_sync_mode(
        &self,
        profile_id: &str,
        sync_mode: &str,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "UPDATE voice_profiles SET sync_mode = ?1, updated_at = ?2 WHERE profile_id = ?3",
            rusqlite::params![
                voice_identity::normalize_sync_mode(sync_mode),
                chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
                profile_id,
            ],
        )?;
        Ok(())
    }

    pub async fn delete_voice_profile(&self, profile_id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "DELETE FROM voice_samples WHERE profile_id = ?1",
            rusqlite::params![profile_id],
        )?;
        conn.execute(
            "DELETE FROM voice_profiles WHERE profile_id = ?1",
            rusqlite::params![profile_id],
        )?;
        Ok(())
    }

    pub async fn enabled_voice_profile(
        &self,
        account_user_id: Option<&str>,
    ) -> Result<Option<VoiceProfileCard>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        load_enabled_voice_profile(&conn, account_user_id)
    }

    pub async fn record_voice_verification(&self, result: &VoiceVerificationResult) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = load_memory_state(&conn)?.unwrap_or_default();
        state.last_voice_verification_status = result.status.clone();
        state.last_voice_verification_at =
            Some(chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string());
        state.last_voice_verification_score = result.score;
        state.last_voice_verification_message = result.message.clone();
        save_memory_state(&conn, &state)?;

        if let Some(profile_id) = &result.profile_id {
            conn.execute(
                "UPDATE voice_profiles
                 SET last_verified_at = ?1,
                     last_verification_score = ?2,
                     updated_at = ?1
                 WHERE profile_id = ?3",
                rusqlite::params![
                    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
                    result.score,
                    profile_id,
                ],
            )?;
        }
        Ok(())
    }

    pub async fn get_memory_center(
        &self,
        rebuild: bool,
        dictionary_words: &[String],
        include_project_memory: bool,
        account_user_id: Option<&str>,
    ) -> Result<MemoryCenter> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        if rebuild || memory_entry_count(&conn, account_user_id)? == 0 {
            rebuild_local_memories(
                &conn,
                dictionary_words,
                include_project_memory,
                account_user_id,
            )?;
        }

        let cards = load_memory_cards(&conn, account_user_id)?;
        let state = load_memory_state(&conn)?.unwrap_or_default();
        let profile =
            build_learning_profile_from_history(&conn, dictionary_words, account_user_id)?;
        let last_updated_at = if state.last_updated_at.trim().is_empty() {
            chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
        } else {
            state.last_updated_at.clone()
        };

        let mut recent_memories = cards
            .iter()
            .filter(|card| card.memory_type == MemoryType::Personal)
            .cloned()
            .collect::<Vec<_>>();
        let mut project_memories = cards
            .iter()
            .filter(|card| card.memory_type == MemoryType::Project)
            .cloned()
            .collect::<Vec<_>>();
        recent_memories.sort_by(|left, right| right.created_at.cmp(&left.created_at));
        project_memories.sort_by(|left, right| right.created_at.cmp(&left.created_at));

        Ok(MemoryCenter {
            last_updated_at: last_updated_at.clone(),
            profile,
            recent_memories,
            project_memories,
            diagnostics: MemoryDiagnostics {
                backend: "local_profile".to_string(),
                total_items: cards.len(),
                last_processed_history_id: state.last_processed_history_id,
                last_updated_at,
                last_ai_summary_status: state.last_ai_summary_status,
                last_ai_summary_at: state.last_ai_summary_at,
                last_ai_summary_error: state.last_ai_summary_error,
                last_screenshot_status: state.last_screenshot_status,
                last_screenshot_at: state.last_screenshot_at,
                last_screenshot_message: state.last_screenshot_message,
                last_voice_verification_status: state.last_voice_verification_status,
                last_voice_verification_at: state.last_voice_verification_at,
                last_voice_verification_score: state.last_voice_verification_score,
                last_voice_verification_message: state.last_voice_verification_message,
            },
        })
    }

    pub async fn upsert_ai_memory_summary(
        &self,
        draft: &memory::AiSummaryDraft,
        include_project_memory: bool,
        account_user_id: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        apply_ai_memory_summary(&conn, draft, include_project_memory, account_user_id)
    }

    pub async fn runtime_memory_context(
        &self,
        query: &str,
        prompt_mode: &str,
        include_project_memory: bool,
        limit: usize,
        account_user_id: Option<&str>,
    ) -> Result<RuntimeMemoryContext> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let cards = load_memory_cards(&conn, account_user_id)?;
        let context = memory::build_runtime_context(
            query,
            prompt_mode,
            &cards,
            include_project_memory,
            limit,
        );
        touch_memory_usage(&conn, &context.snippets)?;
        Ok(context)
    }

    pub async fn rebuild_memories(
        &self,
        dictionary_words: &[String],
        include_project_memory: bool,
        account_user_id: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        rebuild_local_memories(
            &conn,
            dictionary_words,
            include_project_memory,
            account_user_id,
        )
    }

    pub async fn list_memory_history_entries(
        &self,
        account_user_id: Option<&str>,
    ) -> Result<Vec<HistoryEntry>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        fetch_memory_history_rows(&conn, account_user_id)
    }

    pub async fn add_manual_memory(
        &self,
        input: UpsertMemoryInput,
        account_user_id: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let seed = MemorySeed {
            stable_key: format!(
                "manual:{}",
                chrono::Local::now()
                    .timestamp_nanos_opt()
                    .unwrap_or_default()
            ),
            memory_type: input.memory_type,
            source: input.source,
            summary: input.summary,
            tags: input.tags,
            confidence: input.confidence.clamp(0.0, 1.0),
            origin: MemoryOrigin::Manual,
        };
        upsert_memory_seed(&conn, &seed, account_user_id)?;
        growth::dirty(&conn)?;
        Ok(())
    }

    pub async fn delete_memory(&self, id: i64, account_user_id: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        delete_memory_entry(&conn, id, account_user_id)?;
        growth::dirty(&conn)?;
        Ok(())
    }

    pub async fn set_memory_enabled(
        &self,
        id: i64,
        enabled: bool,
        account_user_id: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        set_memory_entry_enabled(&conn, id, enabled, account_user_id)?;
        growth::dirty(&conn)?;
        Ok(())
    }

    pub async fn record_screenshot_diagnostic(
        &self,
        status: &str,
        message: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut state = load_memory_state(&conn)?.unwrap_or_default();
        state.last_screenshot_status = status.to_string();
        state.last_screenshot_at =
            Some(chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string());
        state.last_screenshot_message = message.map(ToString::to_string);
        save_memory_state(&conn, &state)
    }

    pub async fn record_ai_summary_failure(&self, message: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        set_ai_summary_failure(&conn, message)
    }
}

#[derive(Debug, Default)]
struct HistorySnapshot {
    oldest_id: i64,
    latest_id: i64,
    entry_count: usize,
    last_correction_at: Option<String>,
}

fn history_snapshot(conn: &Connection) -> Result<HistorySnapshot> {
    let mut stmt = conn.prepare(
        "SELECT
            COALESCE(MIN(id), 0),
            COALESCE(MAX(id), 0),
            COUNT(*),
            MAX(corrected_at)
         FROM eligible",
    )?;
    let snapshot = stmt.query_row([], |row| {
        Ok(HistorySnapshot {
            oldest_id: row.get::<_, i64>(0)?,
            latest_id: row.get::<_, i64>(1)?,
            entry_count: row.get::<_, i64>(2)?.max(0) as usize,
            last_correction_at: row.get(3)?,
        })
    })?;

    Ok(snapshot)
}

fn fetch_history_entries(
    conn: &Connection,
    after_id: Option<i64>,
) -> Result<Vec<CorpusSourceEntry>> {
    let mut entries = Vec::new();
    let sql = "SELECT
        id,
        created_at,
        app_name,
        app_type,
        raw_text,
        polished_text,
        corrected_text,
        language
     FROM eligible";

    if let Some(id) = after_id {
        let mut stmt = conn.prepare(&format!("{sql} WHERE id > ?1 ORDER BY id ASC"))?;
        let rows = stmt.query_map(rusqlite::params![id], |row| {
            Ok(CorpusSourceEntry {
                id: row.get(0)?,
                created_at: row.get(1)?,
                app_name: row.get(2)?,
                app_type: row.get(3)?,
                raw_text: row.get(4)?,
                polished_text: row.get(5)?,
                corrected_text: row.get(6)?,
                language: row.get(7)?,
            })
        })?;
        for row in rows {
            entries.push(row?);
        }
    } else {
        let mut stmt = conn.prepare(&format!("{sql} ORDER BY id ASC"))?;
        let rows = stmt.query_map([], |row| {
            Ok(CorpusSourceEntry {
                id: row.get(0)?,
                created_at: row.get(1)?,
                app_name: row.get(2)?,
                app_type: row.get(3)?,
                raw_text: row.get(4)?,
                polished_text: row.get(5)?,
                corrected_text: row.get(6)?,
                language: row.get(7)?,
            })
        })?;
        for row in rows {
            entries.push(row?);
        }
    }

    Ok(entries)
}

fn load_corpus_state(conn: &Connection) -> Result<Option<CorpusLearningState>> {
    let mut stmt =
        conn.prepare("SELECT state_json FROM corpus_learning_state WHERE state_key = ?1")?;
    let mut rows = stmt.query(rusqlite::params![CORPUS_STATE_KEY])?;
    if let Some(row) = rows.next()? {
        let state_json: String = row.get(0)?;
        let state = serde_json::from_str::<CorpusLearningState>(&state_json)?;
        Ok(Some(state))
    } else {
        Ok(None)
    }
}

fn save_corpus_state(conn: &Connection, state: &CorpusLearningState) -> Result<()> {
    let state_json = serde_json::to_string(state)?;
    conn.execute(
        "INSERT INTO corpus_learning_state (state_key, state_json)
         VALUES (?1, ?2)
         ON CONFLICT(state_key) DO UPDATE SET state_json = excluded.state_json",
        rusqlite::params![CORPUS_STATE_KEY, state_json],
    )?;
    Ok(())
}

fn build_learning_profile_from_history(
    conn: &Connection,
    dictionary_words: &[String],
    account_user_id: Option<&str>,
) -> Result<LearningProfile> {
    let entries = fetch_memory_history_rows(conn, account_user_id)?;
    Ok(memory::build_learning_profile(&entries, dictionary_words))
}

fn memory_entry_count(conn: &Connection, account_user_id: Option<&str>) -> Result<usize> {
    let count = match account_user_id {
        Some(account_user_id) => conn.query_row(
            "SELECT COUNT(*) FROM memory_entries
             WHERE account_user_id = ?1",
            rusqlite::params![account_user_id],
            |row| row.get::<_, i64>(0),
        )?,
        None => conn.query_row(
            "SELECT COUNT(*) FROM memory_entries WHERE account_user_id IS NULL",
            [],
            |row| row.get::<_, i64>(0),
        )?,
    };
    Ok(count.max(0) as usize)
}

fn rebuild_local_memories(
    conn: &Connection,
    dictionary_words: &[String],
    include_project_memory: bool,
    account_user_id: Option<&str>,
) -> Result<()> {
    let entries = fetch_memory_history_rows(conn, account_user_id)?;
    let profile = memory::build_learning_profile(&entries, dictionary_words);
    let seeds = memory::build_memory_seeds(&entries, &profile, include_project_memory);

    match account_user_id {
        Some(account_user_id) => {
            conn.execute(
                "DELETE FROM memory_entries
                 WHERE trim(origin,'\"') != 'manual' AND (account_user_id = ?1)",
                rusqlite::params![account_user_id],
            )?;
        }
        None => {
            conn.execute(
                "DELETE FROM memory_entries WHERE trim(origin,'\"') != 'manual' AND account_user_id IS NULL",
                [],
            )?;
        }
    }
    for seed in &seeds {
        upsert_memory_seed(conn, seed, account_user_id)?;
    }

    let latest_id = entries.last().map(|entry| entry.id).unwrap_or_default();
    let mut state = load_memory_state(conn)?.unwrap_or_default();
    state.last_processed_history_id = latest_id;
    state.last_updated_at = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    if state.last_ai_summary_status.trim().is_empty() {
        state.last_ai_summary_status = "idle".to_string();
    }
    if state.last_screenshot_status.trim().is_empty() {
        state.last_screenshot_status = "idle".to_string();
    }
    if state.last_voice_verification_status.trim().is_empty() {
        state.last_voice_verification_status = "idle".to_string();
    }
    save_memory_state(conn, &state)
}

fn apply_ai_memory_summary(
    conn: &Connection,
    draft: &memory::AiSummaryDraft,
    include_project_memory: bool,
    account_user_id: Option<&str>,
) -> Result<()> {
    match account_user_id {
        Some(account_user_id) => {
            conn.execute(
                "DELETE FROM memory_entries
                 WHERE trim(origin,'\"') = 'ai' AND (account_user_id = ?1)",
                rusqlite::params![account_user_id],
            )?;
        }
        None => {
            conn.execute(
                "DELETE FROM memory_entries WHERE trim(origin,'\"') = 'ai' AND account_user_id IS NULL",
                [],
            )?;
        }
    }
    for seed in memory::merge_ai_memory_seeds(draft)
        .into_iter()
        .filter(|seed| include_project_memory || seed.memory_type == MemoryType::Personal)
    {
        upsert_memory_seed(conn, &seed, account_user_id)?;
    }

    let mut state = load_memory_state(conn)?.unwrap_or_default();
    state.last_ai_summary_status = "success".to_string();
    state.last_ai_summary_at = Some(chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string());
    state.last_ai_summary_error = None;
    save_memory_state(conn, &state)
}

fn set_ai_summary_failure(conn: &Connection, message: &str) -> Result<()> {
    let mut state = load_memory_state(conn)?.unwrap_or_default();
    state.last_ai_summary_status = "error".to_string();
    state.last_ai_summary_at = Some(chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string());
    state.last_ai_summary_error = Some(message.to_string());
    save_memory_state(conn, &state)
}

fn upsert_memory_seed(
    conn: &Connection,
    seed: &MemorySeed,
    account_user_id: Option<&str>,
) -> Result<()> {
    let tags_json = serde_json::to_string(&seed.tags)?;
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    conn.execute(
        "INSERT INTO memory_entries (
            stable_key,
            memory_type,
            source,
            summary,
            tags_json,
            confidence,
            created_at,
            last_used_at,
            enabled,
            origin,
            account_user_id
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, 1, ?8, ?9)
         ON CONFLICT(stable_key) DO UPDATE SET
            memory_type = excluded.memory_type,
            source = excluded.source,
            summary = excluded.summary,
            tags_json = excluded.tags_json,
            confidence = excluded.confidence,
            origin = excluded.origin,
            account_user_id = excluded.account_user_id",
        rusqlite::params![
            format!("{}:{}", account_user_id.unwrap_or("local"), seed.stable_key),
            serde_json::to_string(&seed.memory_type)?,
            seed.source,
            seed.summary,
            tags_json,
            seed.confidence,
            now,
            serde_json::to_string(&seed.origin)?,
            account_user_id,
        ],
    )?;
    Ok(())
}

fn load_memory_cards(
    conn: &Connection,
    account_user_id: Option<&str>,
) -> Result<Vec<MemoryEntryCard>> {
    let sql = "SELECT
            id,
            stable_key,
            memory_type,
            source,
            summary,
            tags_json,
            confidence,
            created_at,
            last_used_at,
            enabled,
            origin
         FROM memory_entries
         WHERE {} ORDER BY created_at DESC, id DESC";
    let condition = if account_user_id.is_some() {
        "account_user_id = ?1"
    } else {
        "account_user_id IS NULL"
    };
    let query = sql.replace("{}", condition);
    let mut stmt = conn.prepare(&query)?;
    let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<MemoryEntryCard> {
        let memory_type_json: String = row.get(2)?;
        let origin_json: String = row.get(10)?;
        let tags_json: String = row.get(5)?;
        Ok(MemoryEntryCard {
            id: row.get(0)?,
            stable_key: row.get(1)?,
            memory_type: serde_json::from_str(&memory_type_json).unwrap_or(MemoryType::Personal),
            source: row.get(3)?,
            summary: row.get(4)?,
            tags: serde_json::from_str(&tags_json).unwrap_or_default(),
            confidence: row.get(6)?,
            created_at: row.get(7)?,
            last_used_at: row.get(8)?,
            enabled: row.get::<_, i64>(9)? != 0,
            origin: serde_json::from_str(&origin_json).unwrap_or(MemoryOrigin::Local),
        })
    };
    let rows = if let Some(account_user_id) = account_user_id {
        stmt.query_map(rusqlite::params![account_user_id], map_row)?
    } else {
        stmt.query_map([], map_row)?
    };

    let mut cards = Vec::new();
    for row in rows {
        cards.push(row?);
    }
    Ok(cards)
}

fn touch_memory_usage(conn: &Connection, snippets: &[String]) -> Result<()> {
    if snippets.is_empty() {
        return Ok(());
    }
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    for snippet in snippets {
        conn.execute(
            "UPDATE memory_entries SET last_used_at = ?1 WHERE summary = ?2",
            rusqlite::params![now, snippet],
        )?;
    }
    Ok(())
}

fn fetch_memory_history_rows(
    conn: &Connection,
    account_user_id: Option<&str>,
) -> Result<Vec<HistoryEntry>> {
    let sql = "SELECT
        id,
        created_at,
        app_name,
        app_type,
        raw_text,
        polished_text,
        corrected_text,
        corrected_at,
        language,
        duration_ms,
        stt_provider,
        llm_provider,
        prompt_mode
     FROM history
     WHERE growth_scope>=0 AND learning_eligible = 1 AND {}
     ORDER BY id ASC";
    let condition = if account_user_id.is_some() {
        "(account_user_id = ?1)"
    } else {
        "account_user_id IS NULL"
    };
    if let Some(account_user_id) = account_user_id {
        let query = sql.replace("{}", condition);
        fetch_history_rows(conn, &query, rusqlite::params![account_user_id])
    } else {
        let query = sql.replace("{}", condition);
        fetch_history_rows(conn, &query, [])
    }
}

fn delete_memory_entry(conn: &Connection, id: i64, account_user_id: Option<&str>) -> Result<()> {
    match account_user_id {
        Some(account_user_id) => {
            conn.execute(
                "DELETE FROM memory_entries
                 WHERE id = ?1 AND (account_user_id = ?2)",
                rusqlite::params![id, account_user_id],
            )?;
        }
        None => {
            conn.execute(
                "DELETE FROM memory_entries WHERE id = ?1 AND account_user_id IS NULL",
                rusqlite::params![id],
            )?;
        }
    }
    Ok(())
}

fn set_memory_entry_enabled(
    conn: &Connection,
    id: i64,
    enabled: bool,
    account_user_id: Option<&str>,
) -> Result<()> {
    match account_user_id {
        Some(account_user_id) => {
            conn.execute(
                "UPDATE memory_entries
                 SET enabled = ?1
                 WHERE id = ?2 AND (account_user_id = ?3)",
                rusqlite::params![if enabled { 1 } else { 0 }, id, account_user_id],
            )?;
        }
        None => {
            conn.execute(
                "UPDATE memory_entries
                 SET enabled = ?1
                 WHERE id = ?2 AND account_user_id IS NULL",
                rusqlite::params![if enabled { 1 } else { 0 }, id],
            )?;
        }
    }
    Ok(())
}

fn load_voice_profiles(
    conn: &Connection,
    account_user_id: Option<&str>,
) -> Result<Vec<VoiceProfileCard>> {
    let sql = "SELECT
        profile_id,
        account_user_id,
        display_name,
        is_primary,
        enabled,
        sync_mode,
        sample_count,
        enrollment_status,
        threshold,
        created_at,
        updated_at,
        last_verified_at,
        last_verification_score
     FROM voice_profiles
     WHERE {}
     ORDER BY updated_at DESC, created_at DESC";
    let condition = if account_user_id.is_some() {
        "account_user_id = ?1"
    } else {
        "account_user_id IS NULL"
    };
    let query = sql.replace("{}", condition);
    let mut stmt = conn.prepare(&query)?;
    let mapper = |row: &rusqlite::Row<'_>| -> rusqlite::Result<VoiceProfileCard> {
        Ok(VoiceProfileCard {
            profile_id: row.get(0)?,
            account_user_id: row.get(1)?,
            display_name: row.get(2)?,
            is_primary: row.get::<_, i64>(3)? != 0,
            enabled: row.get::<_, i64>(4)? != 0,
            sync_mode: row.get(5)?,
            sample_count: row.get::<_, i64>(6)?.max(0) as usize,
            enrollment_status: row.get(7)?,
            threshold: row.get(8)?,
            created_at: row.get(9)?,
            updated_at: row.get(10)?,
            last_verified_at: row.get(11)?,
            last_verification_score: row.get(12)?,
            samples: Vec::new(),
        })
    };
    let rows = if let Some(account_user_id) = account_user_id {
        stmt.query_map(rusqlite::params![account_user_id], mapper)?
    } else {
        stmt.query_map([], mapper)?
    };
    let mut profiles = Vec::new();
    for row in rows {
        let mut profile = row?;
        profile.samples = load_voice_samples(conn, &profile.profile_id)?;
        profiles.push(profile);
    }
    Ok(profiles)
}

fn load_primary_voice_profile(
    conn: &Connection,
    account_user_id: Option<&str>,
) -> Result<Option<VoiceProfileCard>> {
    let profiles = load_voice_profiles(conn, account_user_id)?;
    Ok(profiles.into_iter().find(|profile| profile.is_primary))
}

fn load_enabled_voice_profile(
    conn: &Connection,
    account_user_id: Option<&str>,
) -> Result<Option<VoiceProfileCard>> {
    let profiles = load_voice_profiles(conn, account_user_id)?;
    Ok(profiles.into_iter().find(|profile| {
        profile.enabled
            && VoiceEnrollmentStatus::from_db(&profile.enrollment_status)
                == VoiceEnrollmentStatus::Ready
    }))
}

fn load_voice_samples(conn: &Connection, profile_id: &str) -> Result<Vec<VoiceSampleCard>> {
    let mut stmt = conn.prepare(
        "SELECT id, sample_index, duration_ms, quality_score, created_at
         FROM voice_samples
         WHERE profile_id = ?1
         ORDER BY sample_index ASC",
    )?;
    let rows = stmt.query_map(rusqlite::params![profile_id], |row| {
        Ok(VoiceSampleCard {
            id: row.get(0)?,
            sample_index: row.get(1)?,
            duration_ms: row.get(2)?,
            quality_score: row.get(3)?,
            created_at: row.get(4)?,
        })
    })?;
    let mut samples = Vec::new();
    for row in rows {
        samples.push(row?);
    }
    Ok(samples)
}

fn refresh_voice_profile_sample_count(conn: &Connection, profile_id: &str) -> Result<()> {
    let sample_count = conn.query_row(
        "SELECT COUNT(*) FROM voice_samples WHERE profile_id = ?1",
        rusqlite::params![profile_id],
        |row| row.get::<_, i64>(0),
    )?;
    conn.execute(
        "UPDATE voice_profiles
         SET sample_count = ?1, updated_at = ?2
         WHERE profile_id = ?3",
        rusqlite::params![
            sample_count.max(0),
            chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            profile_id,
        ],
    )?;
    Ok(())
}

fn load_memory_state(conn: &Connection) -> Result<Option<MemoryState>> {
    let mut stmt =
        conn.prepare("SELECT state_json FROM memory_learning_state WHERE state_key = ?1")?;
    let mut rows = stmt.query(rusqlite::params![MEMORY_STATE_KEY])?;
    if let Some(row) = rows.next()? {
        let state_json: String = row.get(0)?;
        let state = serde_json::from_str::<MemoryState>(&state_json)?;
        Ok(Some(state))
    } else {
        Ok(None)
    }
}

fn save_memory_state(conn: &Connection, state: &MemoryState) -> Result<()> {
    let state_json = serde_json::to_string(state)?;
    conn.execute(
        "INSERT INTO memory_learning_state (state_key, state_json)
         VALUES (?1, ?2)
         ON CONFLICT(state_key) DO UPDATE SET state_json = excluded.state_json",
        rusqlite::params![MEMORY_STATE_KEY, state_json],
    )?;
    Ok(())
}

fn ensure_history_column(conn: &Connection, column_name: &str, definition: &str) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(history)")?;
    let columns = stmt.query_map([], |row| row.get::<_, String>(1))?;
    let exists = columns
        .filter_map(|c| c.ok())
        .any(|name| name == column_name);

    if !exists {
        conn.execute(
            &format!(
                "ALTER TABLE history ADD COLUMN {} {}",
                column_name, definition
            ),
            [],
        )?;
    }

    Ok(())
}

fn ensure_memory_entries_column(
    conn: &Connection,
    column_name: &str,
    definition: &str,
) -> Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(memory_entries)")?;
    let columns = stmt.query_map([], |row| row.get::<_, String>(1))?;
    let exists = columns
        .filter_map(|c| c.ok())
        .any(|name| name == column_name);

    if !exists {
        conn.execute(
            &format!(
                "ALTER TABLE memory_entries ADD COLUMN {} {}",
                column_name, definition
            ),
            [],
        )?;
    }

    Ok(())
}

fn fetch_history_rows<P>(conn: &Connection, sql: &str, params: P) -> Result<Vec<HistoryEntry>>
where
    P: rusqlite::Params,
{
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params, |row| {
        Ok(HistoryEntry {
            id: row.get(0)?,
            created_at: row.get(1)?,
            app_name: row.get(2)?,
            app_type: row.get(3)?,
            raw_text: row.get(4)?,
            polished_text: row.get(5)?,
            corrected_text: row.get(6)?,
            corrected_at: row.get(7)?,
            language: row.get(8)?,
            duration_ms: row.get(9)?,
            stt_provider: row.get(10)?,
            llm_provider: row.get(11)?,
            prompt_mode: row.get(12)?,
        })
    })?;

    let mut entries = Vec::new();
    for row in rows {
        entries.push(row?);
    }
    Ok(entries)
}

fn search_history_entries(
    entries: &[HistoryEntry],
    query: &str,
    limit: usize,
) -> Result<Vec<HistoryEntry>> {
    let mut schema_builder = SchemaBuilder::default();
    let id_field = schema_builder.add_u64_field("id", NumericOptions::default().set_stored());
    let text_indexing = TextFieldIndexing::default()
        .set_tokenizer(CANG_JIE)
        .set_index_option(IndexRecordOption::WithFreqsAndPositions);
    let text_options = TextOptions::default()
        .set_indexing_options(text_indexing)
        .set_stored();
    let content_field = schema_builder.add_text_field("content", text_options.clone());
    let app_field = schema_builder.add_text_field("app_name", text_options);
    let schema = schema_builder.build();

    let index = Index::create_in_ram(schema);
    let tokenizer = CangJieTokenizer {
        worker: Arc::new(Jieba::new()),
        option: TokenizerOption::Default { hmm: false },
    };
    index.tokenizers().register(CANG_JIE, tokenizer);

    let mut writer = index.writer(20_000_000)?;
    for entry in entries {
        let text = entry
            .corrected_text
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| {
                let polished = entry.polished_text.trim();
                if polished.is_empty() {
                    entry.raw_text.trim()
                } else {
                    polished
                }
            });
        let app = entry.app_name.trim();
        writer.add_document(doc!(
            id_field => entry.id.max(0) as u64,
            content_field => text.to_string(),
            app_field => app.to_string(),
        ))?;
    }
    writer.commit()?;

    let reader = index.reader()?;
    let searcher = reader.searcher();
    let parser = QueryParser::for_index(&index, vec![content_field, app_field]);
    let parsed_query = parser.parse_query(query)?;
    let docs = searcher.search(&parsed_query, &TopDocs::with_limit(limit).order_by_score())?;

    let mut by_id = entries
        .iter()
        .cloned()
        .map(|entry| (entry.id, entry))
        .collect::<std::collections::HashMap<_, _>>();

    let mut results = Vec::new();
    for (_, address) in docs {
        let doc: TantivyDocument = searcher.doc(address)?;
        if let Some(value) = doc.get_first(id_field).and_then(|field| field.as_u64()) {
            if let Some(entry) = by_id.remove(&(value as i64)) {
                results.push(entry);
            }
        }
    }

    Ok(results)
}

fn search_archives(
    archives: &[CorpusArchive],
    query: &str,
    limit: usize,
) -> Result<Vec<CorpusArchive>> {
    let mut schema_builder = SchemaBuilder::default();
    let key_field = schema_builder.add_text_field("key", TextOptions::default().set_stored());
    let text_indexing = TextFieldIndexing::default()
        .set_tokenizer(CANG_JIE)
        .set_index_option(IndexRecordOption::WithFreqsAndPositions);
    let text_options = TextOptions::default()
        .set_indexing_options(text_indexing)
        .set_stored();
    let content_field = schema_builder.add_text_field("content", text_options.clone());
    let app_field = schema_builder.add_text_field("apps", text_options.clone());
    let label_field = schema_builder.add_text_field("label", text_options);
    let schema = schema_builder.build();

    let index = Index::create_in_ram(schema);
    let tokenizer = CangJieTokenizer {
        worker: Arc::new(Jieba::new()),
        option: TokenizerOption::Default { hmm: false },
    };
    index.tokenizers().register(CANG_JIE, tokenizer);

    let mut writer = index.writer(20_000_000)?;
    for archive in archives {
        writer.add_document(doc!(
            key_field => archive.key.clone(),
            content_field => archive.full_text.clone(),
            app_field => archive.source_apps.join(" "),
            label_field => archive.label.clone(),
        ))?;
    }
    writer.commit()?;

    let reader = index.reader()?;
    let searcher = reader.searcher();
    let parser = QueryParser::for_index(&index, vec![content_field, app_field, label_field]);
    let parsed_query = parser.parse_query(query)?;
    let docs = searcher.search(&parsed_query, &TopDocs::with_limit(limit).order_by_score())?;

    let mut by_key = archives
        .iter()
        .cloned()
        .map(|archive| (archive.key.clone(), archive))
        .collect::<HashMap<_, _>>();

    let mut results = Vec::new();
    for (_, address) in docs {
        let doc: TantivyDocument = searcher.doc(address)?;
        if let Some(value) = doc.get_first(key_field).and_then(|field| field.as_str()) {
            if let Some(archive) = by_key.remove(value) {
                results.push(archive);
            }
        }
    }

    Ok(results)
}

fn estimate_llm_tokens(text: &str) -> i64 {
    let mut tokens = 0.0f64;
    let mut ascii_run = 0usize;

    for ch in text.chars() {
        if ch.is_whitespace() {
            if ascii_run > 0 {
                tokens += (ascii_run as f64 / 4.0).ceil();
                ascii_run = 0;
            }
            continue;
        }

        if ch.is_ascii_alphanumeric() {
            ascii_run += 1;
            continue;
        }

        if ascii_run > 0 {
            tokens += (ascii_run as f64 / 4.0).ceil();
            ascii_run = 0;
        }

        if ch.is_ascii_punctuation() {
            tokens += 0.5;
        } else {
            tokens += 1.0;
        }
    }

    if ascii_run > 0 {
        tokens += (ascii_run as f64 / 4.0).ceil();
    }

    tokens.round() as i64
}

fn prompt_overhead_tokens(provider: &Option<String>, prompt_mode: &Option<String>) -> i64 {
    let provider_base = match provider.as_deref() {
        Some("deepseek") | Some("openai") | Some("glm") | Some("qwen") | Some("claude") => 220,
        Some(_) => 180,
        None => 180,
    };

    let mode_bonus = match prompt_mode.as_deref() {
        Some("codex") => 120,
        Some("claude") => 100,
        Some("structured") => 70,
        _ => 0,
    };

    provider_base + mode_bonus
}

fn estimate_stt_cost_cny(duration_ms: i64, provider: &Option<String>) -> f64 {
    let hours = duration_ms.max(0) as f64 / 3_600_000.0;
    let rate = match provider.as_deref() {
        Some("volcengine-flash") => 4.5,
        Some("volcengine-standard") => 2.3,
        Some("local-whisper" | "cloud-opus") => 0.0,
        _ => 0.0,
    };
    hours * rate
}

fn estimate_llm_cost_usd(input_tokens: i64, output_tokens: i64, provider: &Option<String>) -> f64 {
    match provider.as_deref() {
        Some("deepseek") => {
            let input_cost = input_tokens.max(0) as f64 / 1_000_000.0 * 0.14;
            let output_cost = output_tokens.max(0) as f64 / 1_000_000.0 * 0.28;
            input_cost + output_cost
        }
        _ => 0.0,
    }
}

// ─── DictionaryStore (SQLite backed) ───

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictionaryEntry {
    pub id: i64,
    pub word: String,
    pub pronunciation: Option<String>,
}

pub struct DictionaryStore {
    conn: Mutex<Connection>,
}

impl DictionaryStore {
    pub fn new(db_path: PathBuf) -> Result<Self> {
        let conn = Connection::open(&db_path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL;")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS dictionary (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                word TEXT NOT NULL,
                pronunciation TEXT
            );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub async fn add(&self, word: &str, pronunciation: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO dictionary (word, pronunciation) VALUES (?1, ?2)",
            rusqlite::params![word, pronunciation],
        )?;
        Ok(())
    }

    pub async fn remove(&self, id: i64) -> Result<()> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "DELETE FROM dictionary WHERE id = ?1",
            rusqlite::params![id],
        )?;
        Ok(())
    }

    pub async fn list(&self) -> Result<Vec<DictionaryEntry>> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare("SELECT id, word, pronunciation FROM dictionary")?;
        let rows = stmt.query_map([], |row| {
            Ok(DictionaryEntry {
                id: row.get(0)?,
                word: row.get(1)?,
                pronunciation: row.get(2)?,
            })
        })?;
        let mut entries = Vec::new();
        for row in rows {
            entries.push(row?);
        }
        Ok(entries)
    }

    pub async fn words(&self) -> Vec<String> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = match conn.prepare("SELECT word FROM dictionary") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = match stmt.query_map([], |row| row.get::<_, String>(0)) {
            Ok(r) => r,
            Err(_) => return Vec::new(),
        };
        rows.filter_map(|r| r.ok()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn legacy_cloud_config() -> AppConfig {
        AppConfig {
            stt_provider: "volcengine-flash".to_string(),
            stt_api_key: "volc-key".to_string(),
            llm_api_key: "llm-key".to_string(),
            llm_model: "deepseek-v4-flash".to_string(),
            ..AppConfig::default()
        }
    }

    fn synthetic_history_entries(count: usize) -> Vec<HistoryEntry> {
        (0..count)
            .map(|idx| {
                let day = (idx % 28) + 1;
                let hour = idx % 24;
                let minute = idx % 60;
                let is_target = idx % 97 == 0;
                let text = if is_target {
                    format!(
                        "这是第 {} 条重点语料，包含 launch stress search target 和归档检索关键字。",
                        idx
                    )
                } else if idx % 2 == 0 {
                    format!(
                        "第 {} 条测试历史，主要覆盖语音输入、Prompt 生成、翻译和弹窗问答。",
                        idx
                    )
                } else {
                    format!(
                        "Synthetic history entry {} for archive search, prompt workflow, and stability checks.",
                        idx
                    )
                };

                HistoryEntry {
                    id: idx as i64 + 1,
                    created_at: format!("2026-05-{day:02}T{hour:02}:{minute:02}:00"),
                    app_name: if idx % 3 == 0 {
                        "Weixin.exe".into()
                    } else if idx % 3 == 1 {
                        "Codex.exe".into()
                    } else {
                        "Chrome.exe".into()
                    },
                    app_type: if idx % 3 == 0 {
                        "chat".into()
                    } else if idx % 3 == 1 {
                        "code".into()
                    } else {
                        "general".into()
                    },
                    raw_text: text.clone(),
                    polished_text: text,
                    corrected_text: None,
                    corrected_at: None,
                    language: Some(if idx % 2 == 0 { "zh" } else { "en" }.into()),
                    duration_ms: None,
                    stt_provider: None,
                    llm_provider: None,
                    prompt_mode: None,
                }
            })
            .collect()
    }

    #[test]
    fn migration_needed_for_default_local_placeholder_and_missing_llm() {
        let current = AppConfig::default();

        assert!(config_needs_legacy_migration(&current));
    }

    #[test]
    fn legacy_single_hotkey_remains_the_stop_key() {
        let cfg = config_from_store_value(serde_json::json!({"hotkey":"F7", "stt_provider":"cloud-opus", "stt_corrections":[{"from":"语因","to":"语音","enabled":true}]})).unwrap();
        assert_eq!(cfg.hotkey, "F7");
        assert_eq!(cfg.stop_hotkey, "F7");
        assert_eq!(cfg.stt_corrections.len(), 1);
        let cfg =
            config_from_store_value(serde_json::json!({"hotkey":"F7","stop_hotkey":"F9"})).unwrap();
        assert_eq!(cfg.stop_hotkey, "F9");
    }

    #[test]
    fn legacy_config_does_not_change_cloud_opus_route() {
        let current = AppConfig::default();
        let merged = merge_legacy_config(&current, &legacy_cloud_config()).unwrap();
        assert_eq!(merged.stt_provider, "cloud-opus");
        assert!(merged.stt_api_key.is_empty());
    }

    #[test]
    fn merge_legacy_repairs_default_local_stt() {
        let mut current = AppConfig::default();
        // 旧版的本地识别占位值与新版默认云端入口分开验证。
        current.stt_provider = "local-whisper".into();
        current.stt_api_key = "local-whisper".into();
        current.auto_intent_enabled = true;
        current.max_recording_seconds = 180;
        let legacy = legacy_cloud_config();

        let merged =
            merge_legacy_config(&current, &legacy).expect("legacy credentials should merge");

        assert_eq!(merged.stt_provider, "volcengine-flash");
        assert_eq!(merged.stt_api_key, "volc-key");
        assert_eq!(merged.llm_api_key, "llm-key");
        assert_eq!(merged.llm_model, "deepseek-v4-flash");
        assert_eq!(merged.prompt_role, "default");
        assert!(merged.auto_intent_enabled);
        assert_eq!(merged.max_recording_seconds, 180);
    }

    #[test]
    fn merge_legacy_stt_when_cloud_provider_has_placeholder_key() {
        let mut current = AppConfig::default();
        current.stt_provider = "volcengine-standard".to_string();
        current.stt_api_key = "local-whisper".to_string();
        current.llm_api_key = "current-llm".to_string();
        let legacy = legacy_cloud_config();

        let merged = merge_legacy_config(&current, &legacy).expect("legacy stt should merge");

        assert_eq!(merged.stt_provider, "volcengine-standard");
        assert_eq!(merged.stt_api_key, "volc-key");
        assert_eq!(merged.llm_api_key, "current-llm");
    }

    #[test]
    fn config_from_store_value_backfills_missing_new_fields() {
        let value = serde_json::json!({
            "hotkey": "AltRight",
            "stop_hotkey": "AltRight",
            "stt_provider": "volcengine-standard",
            "stt_api_key": "test-key",
            "llm_provider": "deepseek",
            "llm_api_key": "llm-key"
        });

        let config = config_from_store_value(value).expect("config should parse");

        assert!(!config.screenshot_hotkey.is_empty());
        assert!(!config.translate_hotkey.is_empty());
        assert!(!config.prompt_hotkey.is_empty());
        assert!(!config.ask_hotkey.is_empty());
        assert_eq!(config.hotkey_mode, AppConfig::default().hotkey_mode);
        assert_eq!(config.output_mode, AppConfig::default().output_mode);
    }

    #[test]
    fn config_from_store_value_normalizes_invalid_empty_bindings() {
        let value = serde_json::json!({
            "hotkey": "",
            "translate_hotkey": "",
            "prompt_hotkey": "",
            "ask_hotkey": "",
            "screenshot_hotkey": "",
            "stop_hotkey": "",
            "hotkey_mode": "weird",
            "output_mode": "mystery",
            "max_recording_seconds": 0
        });

        let config = config_from_store_value(value).expect("config should normalize");
        let defaults = AppConfig::default();

        assert_eq!(config.hotkey, defaults.hotkey);
        assert_eq!(config.translate_hotkey, defaults.translate_hotkey);
        assert_eq!(config.prompt_hotkey, defaults.prompt_hotkey);
        assert_eq!(config.ask_hotkey, defaults.ask_hotkey);
        assert_eq!(config.screenshot_hotkey, defaults.screenshot_hotkey);
        assert_eq!(config.stop_hotkey, defaults.stop_hotkey);
        assert_eq!(config.hotkey_mode, defaults.hotkey_mode);
        assert_eq!(config.output_mode, defaults.output_mode);
        assert_eq!(config.max_recording_seconds, defaults.max_recording_seconds);
    }

    #[test]
    fn config_from_store_value_keeps_valid_fields_when_one_field_has_wrong_type() {
        let value = serde_json::json!({
            "hotkey": "F8",
            "prompt_hotkey": "Ctrl+9",
            "auto_intent_enabled": true,
            "max_recording_seconds": "oops",
            "output_mode": "clipboard"
        });

        let config = config_from_store_value(value).expect("config should salvage valid fields");
        let defaults = AppConfig::default();

        assert_eq!(config.hotkey, "F8");
        assert_eq!(config.prompt_hotkey, "Ctrl+9");
        assert!(config.auto_intent_enabled);
        assert_eq!(config.output_mode, "clipboard");
        assert_eq!(config.max_recording_seconds, defaults.max_recording_seconds);
    }

    #[test]
    fn do_not_merge_incompatible_legacy_stt_key() {
        let mut current = AppConfig::default();
        current.stt_provider = "deepgram".to_string();
        current.stt_api_key = "local-whisper".to_string();
        current.llm_api_key = "current-llm".to_string();
        let legacy = legacy_cloud_config();

        assert!(merge_legacy_config(&current, &legacy).is_none());
    }

    #[test]
    fn do_not_replace_existing_valid_credentials() {
        let mut current = AppConfig::default();
        current.stt_provider = "volcengine-standard".to_string();
        current.stt_api_key = "current-stt".to_string();
        current.llm_api_key = "current-llm".to_string();
        let legacy = legacy_cloud_config();

        assert!(merge_legacy_config(&current, &legacy).is_none());
    }

    #[test]
    fn tantivy_search_matches_chinese_content_and_app_names() {
        let entries = vec![
            HistoryEntry {
                id: 1,
                created_at: "2026-05-09T10:00:00".into(),
                app_name: "Weixin.exe".into(),
                app_type: "chat".into(),
                raw_text: "帮我把这段话整理成给 AI 的 prompt".into(),
                polished_text: "帮我把这段话整理成给 AI 的 prompt".into(),
                corrected_text: None,
                corrected_at: None,
                language: Some("zh".into()),
                duration_ms: None,
                stt_provider: None,
                llm_provider: None,
                prompt_mode: None,
            },
            HistoryEntry {
                id: 2,
                created_at: "2026-05-09T11:00:00".into(),
                app_name: "Codex.exe".into(),
                app_type: "code".into(),
                raw_text: "请排查历史搜索为什么找不到原文".into(),
                polished_text: "请排查历史搜索为什么找不到原文".into(),
                corrected_text: None,
                corrected_at: None,
                language: Some("zh".into()),
                duration_ms: None,
                stt_provider: None,
                llm_provider: None,
                prompt_mode: None,
            },
        ];

        let content_results =
            search_history_entries(&entries, "找不到原文", 10).expect("search should work");
        assert_eq!(content_results.first().map(|entry| entry.id), Some(2));

        let app_results =
            search_history_entries(&entries, "Weixin", 10).expect("app name search should work");
        assert_eq!(app_results.first().map(|entry| entry.id), Some(1));
    }

    #[test]
    fn tantivy_archive_search_matches_archive_text() {
        let archives = vec![
            CorpusArchive {
                key: "2026-05-09".into(),
                label: "2026-05-09".into(),
                period: "day".into(),
                entry_count: 2,
                total_characters: 42,
                language_breakdown: vec![],
                source_apps: vec!["Weixin.exe".into()],
                full_text: "[09:00] Weixin.exe: 帮我做一个儿童作业批改产品网站".into(),
            },
            CorpusArchive {
                key: "2026-W18".into(),
                label: "2026-W18".into(),
                period: "week".into(),
                entry_count: 3,
                total_characters: 50,
                language_breakdown: vec![],
                source_apps: vec!["Codex.exe".into()],
                full_text: "[10:00] Codex.exe: 请排查历史搜索为什么找不到归档".into(),
            },
        ];

        let results =
            search_archives(&archives, "找不到归档", 10).expect("archive search should work");
        assert_eq!(
            results.first().map(|archive| archive.key.as_str()),
            Some("2026-W18")
        );
    }

    #[test]
    fn launch_scale_history_search_stays_within_budget() {
        let entries = synthetic_history_entries(5_000);
        let started = Instant::now();
        let results = search_history_entries(&entries, "launch stress search target", 50)
            .expect("search should work");
        let elapsed = started.elapsed();

        assert!(!results.is_empty());
        assert!(
            elapsed.as_secs_f64() < 5.0,
            "history search took too long: {:?}",
            elapsed
        );
    }

    #[test]
    fn launch_scale_archive_search_stays_within_budget() {
        let entries = synthetic_history_entries(5_000);
        let corpus_entries = entries
            .iter()
            .map(|entry| CorpusSourceEntry {
                id: entry.id,
                created_at: entry.created_at.clone(),
                app_name: entry.app_name.clone(),
                app_type: entry.app_type.clone(),
                raw_text: entry.raw_text.clone(),
                polished_text: entry.polished_text.clone(),
                corrected_text: entry.corrected_text.clone(),
                language: entry.language.clone(),
            })
            .collect::<Vec<_>>();
        let archives = crate::corpus::archives_for_entries(&corpus_entries, 180, 60);

        let started = Instant::now();
        let results = search_archives(&archives.daily, "归档检索关键字", 20)
            .expect("archive search should work");
        let elapsed = started.elapsed();

        assert!(!results.is_empty());
        assert!(
            elapsed.as_secs_f64() < 5.0,
            "archive search took too long: {:?}",
            elapsed
        );
    }
}
