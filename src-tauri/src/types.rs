use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BridgeStatus {
    Starting,
    Connected,
    Restarting,
    Failed,
    Missing,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MediaSessionOption {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaState {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_app_id: String,
    pub available_sessions: Vec<MediaSessionOption>,
    pub thumbnail_base64: Option<String>,
    pub thumbnail_key: String,
    pub status: PlaybackStatus,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub last_updated_unix_ms: i64,
    pub playback_rate: f64,
    pub is_auto_selected: bool,
    pub can_seek: bool,
    pub can_prev: bool,
    pub can_next: bool,
}

impl Default for MediaState {
    fn default() -> Self {
        Self {
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            source_app_id: String::new(),
            available_sessions: Vec::new(),
            thumbnail_base64: None,
            thumbnail_key: String::new(),
            status: PlaybackStatus::Stopped,
            position_ms: 0,
            duration_ms: 0,
            last_updated_unix_ms: 0,
            playback_rate: 1.0,
            is_auto_selected: true,
            can_seek: false,
            can_prev: false,
            can_next: false,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SmtcCommand {
    Toggle,
    Play,
    Pause,
    Next,
    Prev,
    #[serde(rename_all = "camelCase")]
    Seek { position_ms: i64 },
    #[serde(rename_all = "camelCase")]
    SelectSession { source_app_id: String },
    #[serde(rename_all = "camelCase")]
    SetIgnoredApps { source_app_ids: Vec<String> },
    Refresh,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayModeState {
    pub edit_mode: bool,
    pub hard_locked: bool,
    pub settings_open: bool,
    pub overlay_visible: bool,
    pub toast_message: Option<String>,
    pub toast_nonce: u64,
}

impl Default for OverlayModeState {
    fn default() -> Self {
        Self {
            edit_mode: false,
            hard_locked: false,
            settings_open: false,
            overlay_visible: true,
            toast_message: None,
            toast_nonce: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum LyricsStatus {
    Idle,
    Loading,
    Synced,
    Plain,
    Instrumental,
    NotFound,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JapaneseLineData {
    pub kana: String,
    pub romaji: String,
    pub kana_words: Vec<String>,
    pub romaji_words: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LrcLibRecord {
    pub id: i64,
    #[serde(default)]
    pub track_name: String,
    #[serde(default)]
    pub artist_name: String,
    #[serde(default)]
    pub album_name: String,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub instrumental: bool,
    #[serde(default)]
    pub plain_lyrics: Option<String>,
    #[serde(default)]
    pub synced_lyrics: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsState {
    pub track_key: String,
    pub clean_title: String,
    pub clean_artist: String,
    pub status: LyricsStatus,
    pub synced_lyrics: Option<String>,
    pub plain_lyrics: Option<String>,
    pub instrumental: bool,
    pub offset_ms: i64,
    pub is_manual_override: bool,
    pub matched_record: Option<LrcLibRecord>,
    pub is_japanese: bool,
    pub japanese_lines: HashMap<usize, JapaneseLineData>,
    pub translations: HashMap<usize, String>,
    pub translation_lang: Option<String>,
    pub translation_loading: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
}

impl Default for LyricsState {
    fn default() -> Self {
        Self {
            track_key: String::new(),
            clean_title: String::new(),
            clean_artist: String::new(),
            status: LyricsStatus::Idle,
            synced_lyrics: None,
            plain_lyrics: None,
            instrumental: false,
            offset_ms: 0,
            is_manual_override: false,
            matched_record: None,
            is_japanese: false,
            japanese_lines: HashMap::new(),
            translations: HashMap::new(),
            translation_lang: None,
            translation_loading: false,
            error_message: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractiveRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResizeDirection {
    N,
    S,
    E,
    W,
    Ne,
    Nw,
    Se,
    Sw,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub fn unix_ms_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
