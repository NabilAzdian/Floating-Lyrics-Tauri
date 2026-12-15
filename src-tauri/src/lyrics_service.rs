use crate::japanese::{is_japanese_text, JapaneseService};
use crate::kugou_krc::fetch_kugou_word_synced_lyrics;
use crate::lyrics_matcher::{has_word_timing, pick_best_candidate};
use crate::netease_yrc::fetch_netease_word_synced_lyrics;
use crate::settings::LanguageSettings;
use crate::title_cleaner::{clean_track_metadata, CleanedTrackMetadata};
use crate::translation::TranslationService;
use crate::types::{unix_ms_now, LrcLibRecord, LyricsState, LyricsStatus, MediaState};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const LRCLIB_BASE: &str = "https://lrclib.net";
const USER_AGENT: &str = "FloatingLyricsApp/0.3.0";
const NOT_FOUND_TTL_MS: i64 = 12 * 60 * 60 * 1000;
const MAX_CACHE_ENTRIES: usize = 250;

fn lrc_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]").unwrap())
}

fn enhanced_word_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>").unwrap())
}

fn extract_ordered_synced_line_texts(lrc_content: &str) -> Vec<String> {
    let mut rows: Vec<(i64, String)> = Vec::new();
    for raw_line in lrc_content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let matches: Vec<_> = lrc_tag_re().captures_iter(trimmed).collect();
        if matches.is_empty() {
            continue;
        }
        let no_lrc = lrc_tag_re().replace_all(trimmed, "");
        let text = enhanced_word_tag_re().replace_all(&no_lrc, "").trim().to_string();

        for caps in matches {
            let minutes = caps[1].parse::<i64>().unwrap_or(-1);
            let seconds = caps[2].parse::<i64>().unwrap_or(-1);
            let frac_raw = caps.get(3).map(|m| m.as_str()).unwrap_or("0");
            let ms_part = match frac_raw.len() {
                1 => frac_raw.parse::<i64>().unwrap_or(0) * 100,
                2 => frac_raw.parse::<i64>().unwrap_or(0) * 10,
                _ => frac_raw[..3.min(frac_raw.len())].parse::<i64>().unwrap_or(0),
            };
            if minutes < 0 || seconds < 0 {
                continue;
            }
            rows.push((minutes * 60_000 + seconds * 1000 + ms_part, text.clone()));
        }
    }
    rows.sort_by_key(|(t, _)| *t);
    rows.into_iter().map(|(_, s)| s).collect()
}

fn extract_ordered_plain_line_texts(plain_content: &str) -> Vec<String> {
    plain_content.lines().map(|l| l.trim().to_string()).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CacheEntry {
    fetched_at: i64,
    record: Option<LrcLibRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct TrackOverrideEntry {
    #[serde(default)]
    offset_ms: Option<i64>,
    #[serde(default)]
    selected_record: Option<LrcLibRecord>,
    #[serde(default)]
    updated_at: i64,
}

struct InnerState {
    cache_path: PathBuf,
    overrides_path: PathBuf,
    cache: HashMap<String, CacheEntry>,
    overrides: HashMap<String, TrackOverrideEntry>,
    active_track_key: String,
    active_duration_sec: i64,
    current_state: LyricsState,
    language_config: LanguageSettings,
    fetch_task: Option<tauri::async_runtime::JoinHandle<()>>,
    enrich_task: Option<tauri::async_runtime::JoinHandle<()>>,
}

pub struct LyricsService {
    app: AppHandle,
    client: reqwest::Client,
    japanese: Arc<JapaneseService>,
    translation: Arc<TranslationService>,
    inner: Arc<tokio::sync::Mutex<InnerState>>,
    fetch_gen: Arc<AtomicU64>,
    enrich_gen: Arc<AtomicU64>,
}

impl LyricsService {
    pub fn new(app: AppHandle, app_data_dir: PathBuf, language_config: LanguageSettings) -> Self {
        let cache_path = app_data_dir.join("lyrics-cache.json");
        let overrides_path = app_data_dir.join("track-overrides.json");

        let mut cache: HashMap<String, CacheEntry> = fs::read_to_string(&cache_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        cache.retain(|k, _| k.starts_with("v3::"));

        let overrides: HashMap<String, TrackOverrideEntry> = fs::read_to_string(&overrides_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Self {
            app,
            client,
            japanese: Arc::new(JapaneseService::new(app_data_dir.clone())),
            translation: Arc::new(TranslationService::new(app_data_dir)),
            inner: Arc::new(tokio::sync::Mutex::new(InnerState {
                cache_path,
                overrides_path,
                cache,
                overrides,
                active_track_key: String::new(),
                active_duration_sec: 0,
                current_state: LyricsState::default(),
                language_config,
                fetch_task: None,
                enrich_task: None,
            })),
            fetch_gen: Arc::new(AtomicU64::new(0)),
            enrich_gen: Arc::new(AtomicU64::new(0)),
        }
    }

    pub async fn get_state(&self) -> LyricsState {
        self.inner.lock().await.current_state.clone()
    }

    pub async fn update_language_config(self: &Arc<Self>, next: LanguageSettings) {
        let should_enrich = {
            let mut inner = self.inner.lock().await;
            let changed = inner.language_config.auto_romaji != next.auto_romaji
                || inner.language_config.translate_enabled != next.translate_enabled
                || inner.language_config.translate_target_lang != next.translate_target_lang;
            inner.language_config = next;
            changed
                && matches!(
                    inner.current_state.status,
                    LyricsStatus::Synced | LyricsStatus::Plain
                )
        };

        if should_enrich {
            self.trigger_enrich().await;
        }
    }

    pub async fn handle_media_state(self: &Arc<Self>, media: &MediaState) {
        if media.title.trim().is_empty() {
            self.fetch_gen.fetch_add(1, Ordering::SeqCst);
            self.enrich_gen.fetch_add(1, Ordering::SeqCst);
            let mut inner = self.inner.lock().await;
            if let Some(h) = inner.fetch_task.take() {
                h.abort();
            }
            if let Some(h) = inner.enrich_task.take() {
                h.abort();
            }
            if !inner.active_track_key.is_empty() {
                inner.active_track_key.clear();
                inner.active_duration_sec = 0;
                inner.current_state = LyricsState::default();
                self.emit_state(&inner.current_state);
            }
            return;
        }

        let cleaned = clean_track_metadata(
            &media.title,
            &media.artist,
            &media.album,
            &media.source_app_id,
            media.duration_ms,
        );

        let mut need_fetch = false;
        let mut need_enrich = false;

        {
            let mut inner = self.inner.lock().await;
            let is_same_track = cleaned.track_key == inner.active_track_key;
            let duration_arrived_later = is_same_track
                && inner.active_duration_sec == 0
                && cleaned.duration_sec > 0
                && !inner.current_state.is_manual_override
                && inner.current_state.status != LyricsStatus::Synced;

            if is_same_track && !duration_arrived_later {
                return;
            }

            self.fetch_gen.fetch_add(1, Ordering::SeqCst);
            self.enrich_gen.fetch_add(1, Ordering::SeqCst);
            if let Some(h) = inner.fetch_task.take() {
                h.abort();
            }
            if let Some(h) = inner.enrich_task.take() {
                h.abort();
            }

            inner.active_track_key = cleaned.track_key.clone();
            inner.active_duration_sec = cleaned.duration_sec;

            let ov = inner.overrides.get(&cleaned.track_key).cloned();
            let offset_ms = ov.as_ref().and_then(|o| o.offset_ms).unwrap_or(0);

            if let Some(record) = ov.and_then(|o| o.selected_record) {
                let next = build_state_from_record(
                    &cleaned.track_key,
                    &cleaned.title,
                    &cleaned.artist,
                    &record,
                    offset_ms,
                    true,
                );
                inner.current_state = next.clone();
                self.emit_state(&next);
                need_enrich = true;
            } else {
                let cache_key = format!("v3::{}::{}", cleaned.track_key, cleaned.duration_sec);
                let cached = inner.cache.get(&cache_key).cloned();
                if let Some(entry) = cached {
                    let valid = entry.record.is_some()
                        || (unix_ms_now() - entry.fetched_at < NOT_FOUND_TTL_MS);
                    if valid {
                        if let Some(record) = entry.record {
                            let next = build_state_from_record(
                                &cleaned.track_key,
                                &cleaned.title,
                                &cleaned.artist,
                                &record,
                                offset_ms,
                                false,
                            );
                            inner.current_state = next.clone();
                            self.emit_state(&next);
                            need_enrich = true;
                        } else {
                            let next = build_not_found_state(
                                &cleaned.track_key,
                                &cleaned.title,
                                &cleaned.artist,
                                offset_ms,
                            );
                            inner.current_state = next.clone();
                            self.emit_state(&next);
                        }
                    } else {
                        need_fetch = true;
                    }
                } else {
                    need_fetch = true;
                }
            }

            if need_fetch {
                let loading = LyricsState {
                    track_key: cleaned.track_key.clone(),
                    clean_title: cleaned.title.clone(),
                    clean_artist: cleaned.artist.clone(),
                    status: LyricsStatus::Loading,
                    offset_ms,
                    ..Default::default()
                };
                inner.current_state = loading.clone();
                self.emit_state(&loading);

                let gen = self.fetch_gen.fetch_add(1, Ordering::SeqCst) + 1;
                let this = Arc::clone(self);
                let cleaned_clone = cleaned.clone();
                let handle = tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    if this.fetch_gen.load(Ordering::SeqCst) != gen {
                        return;
                    }
                    this.fetch_and_apply_lyrics(cleaned_clone, gen).await;
                });
                inner.fetch_task = Some(handle);
            }
        }

        if need_enrich {
            self.trigger_enrich().await;
        }
    }

    async fn fetch_and_apply_lyrics(self: &Arc<Self>, cleaned: CleanedTrackMetadata, gen: u64) {
        let lrclib_fut = self.fetch_lrclib(&cleaned);
        let karaoke_fut = async {
            if let Some(yrc) =
                fetch_netease_word_synced_lyrics(&self.client, &cleaned.title, &cleaned.artist, cleaned.duration_sec).await
            {
                return Some(yrc);
            }
            fetch_kugou_word_synced_lyrics(&self.client, &cleaned.title, &cleaned.artist, cleaned.duration_sec).await
        };

        let (lrclib_res, karaoke_res) = tokio::join!(lrclib_fut, karaoke_fut);
        if self.fetch_gen.load(Ordering::SeqCst) != gen {
            return;
        }

        let mut best_record = lrclib_res;
        if let Some(k) = karaoke_res {
            let lrclib_has_words = has_word_timing(best_record.as_ref());
            let is_inst = best_record.as_ref().map(|r| r.instrumental).unwrap_or(false);
            if !lrclib_has_words && !is_inst {
                best_record = Some(k);
            }
        }

        let cache_key = format!("v3::{}::{}", cleaned.track_key, cleaned.duration_sec);
        let should_enrich = {
            let mut inner = self.inner.lock().await;
            if inner.active_track_key != cleaned.track_key {
                return;
            }

            inner.cache.insert(
                cache_key,
                CacheEntry {
                    fetched_at: unix_ms_now(),
                    record: best_record.clone(),
                },
            );
            if inner.cache.len() > MAX_CACHE_ENTRIES {
                let mut keys: Vec<(String, i64)> = inner
                    .cache
                    .iter()
                    .map(|(k, v)| (k.clone(), v.fetched_at))
                    .collect();
                keys.sort_by_key(|(_, ts)| *ts);
                let to_remove = inner.cache.len() - MAX_CACHE_ENTRIES;
                for (k, _) in keys.into_iter().take(to_remove) {
                    inner.cache.remove(&k);
                }
            }
            save_json(&inner.cache_path, &inner.cache);

            let offset_ms = inner
                .overrides
                .get(&cleaned.track_key)
                .and_then(|o| o.offset_ms)
                .unwrap_or(0);

            if let Some(ref record) = best_record {
                let next = build_state_from_record(
                    &cleaned.track_key,
                    &cleaned.title,
                    &cleaned.artist,
                    record,
                    offset_ms,
                    false,
                );
                inner.current_state = next.clone();
                self.emit_state(&next);
                true
            } else {
                let next = build_not_found_state(
                    &cleaned.track_key,
                    &cleaned.title,
                    &cleaned.artist,
                    offset_ms,
                );
                inner.current_state = next.clone();
                self.emit_state(&next);
                false
            }
        };

        if should_enrich {
            self.trigger_enrich().await;
        }
    }

    async fn trigger_enrich(self: &Arc<Self>) {
        let (state, lang_cfg, gen) = {
            let mut inner = self.inner.lock().await;
            if let Some(h) = inner.enrich_task.take() {
                h.abort();
            }
            let gen = self.enrich_gen.fetch_add(1, Ordering::SeqCst) + 1;
            (
                inner.current_state.clone(),
                inner.language_config.clone(),
                gen,
            )
        };

        if !matches!(state.status, LyricsStatus::Synced | LyricsStatus::Plain) {
            return;
        }

        let lines = if state.status == LyricsStatus::Synced {
            state
                .synced_lyrics
                .as_deref()
                .map(extract_ordered_synced_line_texts)
                .unwrap_or_default()
        } else {
            state
                .plain_lyrics
                .as_deref()
                .map(extract_ordered_plain_line_texts)
                .unwrap_or_default()
        };

        if lines.is_empty() {
            return;
        }

        let is_jp = is_japanese_text(&lines.join("\n"));
        let cache_id = if let Some(ref rec) = state.matched_record {
            format!("{}#{}#{:?}", state.track_key, rec.id, state.status)
        } else {
            format!("{}#{:?}", state.track_key, state.status)
        };

        let need_romaji = is_jp && lang_cfg.auto_romaji;
        let need_translate = lang_cfg.translate_enabled;
        let target_lang = lang_cfg.translate_target_lang.clone();

        if !need_romaji && !need_translate {
            let mut inner = self.inner.lock().await;
            if inner.current_state.track_key == state.track_key {
                inner.current_state.is_japanese = is_jp;
                inner.current_state.japanese_lines.clear();
                inner.current_state.translations.clear();
                inner.current_state.translation_lang = None;
                inner.current_state.translation_loading = false;
                self.emit_state(&inner.current_state);
            }
            return;
        }

        {
            let mut inner = self.inner.lock().await;
            if inner.current_state.track_key != state.track_key {
                return;
            }
            inner.current_state.is_japanese = is_jp;
            if need_translate {
                inner.current_state.translation_lang = Some(target_lang.clone());
                inner.current_state.translation_loading = true;
            } else {
                inner.current_state.translations.clear();
                inner.current_state.translation_lang = None;
                inner.current_state.translation_loading = false;
            }
            if !need_romaji {
                inner.current_state.japanese_lines.clear();
            }
            self.emit_state(&inner.current_state);
        }

        let this = Arc::clone(self);
        let handle = tauri::async_runtime::spawn(async move {
            let jp_fut = {
                let jp = Arc::clone(&this.japanese);
                let cid = cache_id.clone();
                let lns = lines.clone();
                async move {
                    if !need_romaji {
                        return HashMap::new();
                    }
                    tokio::task::spawn_blocking(move || jp.convert_lines(&cid, &lns))
                        .await
                        .unwrap_or_default()
                }
            };

            let tr_fut = {
                let tr = Arc::clone(&this.translation);
                let client = this.client.clone();
                let cid = cache_id.clone();
                let lns = lines.clone();
                let tl = target_lang.clone();
                async move {
                    if !need_translate {
                        return HashMap::new();
                    }
                    if !tr.has_cache(&cid, &tl) {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                    }
                    tr.translate_lines(&client, &cid, &lns, &tl).await
                }
            };

            let (japanese_lines, translations) = tokio::join!(jp_fut, tr_fut);
            if this.enrich_gen.load(Ordering::SeqCst) != gen {
                return;
            }

            let mut inner = this.inner.lock().await;
            if inner.current_state.track_key != state.track_key {
                return;
            }
            inner.current_state.is_japanese = is_jp;
            inner.current_state.japanese_lines = if need_romaji {
                japanese_lines
            } else {
                HashMap::new()
            };
            inner.current_state.translations = if need_translate {
                translations
            } else {
                HashMap::new()
            };
            inner.current_state.translation_lang = if need_translate {
                Some(target_lang)
            } else {
                None
            };
            inner.current_state.translation_loading = false;
            this.emit_state(&inner.current_state);
        });

        let mut inner = self.inner.lock().await;
        inner.enrich_task = Some(handle);
    }

    pub async fn adjust_offset(&self, delta_ms: i64) -> LyricsState {
        let mut inner = self.inner.lock().await;
        if inner.active_track_key.is_empty() {
            return inner.current_state.clone();
        }
        let next = (inner.current_state.offset_ms + delta_ms).clamp(-30_000, 30_000);
        self.save_offset_locked(&mut inner, next)
    }

    pub async fn reset_offset(&self) -> LyricsState {
        let mut inner = self.inner.lock().await;
        if inner.active_track_key.is_empty() {
            return inner.current_state.clone();
        }
        self.save_offset_locked(&mut inner, 0)
    }

    fn save_offset_locked(&self, inner: &mut InnerState, clamped: i64) -> LyricsState {
        let key = inner.active_track_key.clone();
        let entry = inner.overrides.entry(key).or_default();
        entry.offset_ms = Some(clamped);
        entry.updated_at = unix_ms_now();
        save_json(&inner.overrides_path, &inner.overrides);
        inner.current_state.offset_ms = clamped;
        self.emit_state(&inner.current_state);
        inner.current_state.clone()
    }

    pub async fn search_manual(&self, query: &str) -> Vec<LrcLibRecord> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        self.fetch_search(trimmed)
            .await
            .into_iter()
            .filter(|item| {
                item.synced_lyrics
                    .as_deref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
                    || item
                        .plain_lyrics
                        .as_deref()
                        .map(|s| !s.trim().is_empty())
                        .unwrap_or(false)
                    || item.instrumental
            })
            .collect()
    }

    pub async fn select_manual_lyric(self: &Arc<Self>, record: LrcLibRecord) -> LyricsState {
        let next = {
            let mut inner = self.inner.lock().await;
            if inner.active_track_key.is_empty() {
                return inner.current_state.clone();
            }
            let key = inner.active_track_key.clone();
            let entry = inner.overrides.entry(key.clone()).or_default();
            entry.selected_record = Some(record.clone());
            entry.updated_at = unix_ms_now();
            let offset_ms = entry.offset_ms.unwrap_or(inner.current_state.offset_ms);
            save_json(&inner.overrides_path, &inner.overrides);

            let title = if inner.current_state.clean_title.is_empty() {
                record.track_name.clone()
            } else {
                inner.current_state.clean_title.clone()
            };
            let artist = if inner.current_state.clean_artist.is_empty() {
                record.artist_name.clone()
            } else {
                inner.current_state.clean_artist.clone()
            };

            let next = build_state_from_record(&key, &title, &artist, &record, offset_ms, true);
            inner.current_state = next.clone();
            self.emit_state(&next);
            next
        };

        self.trigger_enrich().await;
        next
    }

    async fn fetch_lrclib(&self, cleaned: &CleanedTrackMetadata) -> Option<LrcLibRecord> {
        let mut best: Option<LrcLibRecord> = None;
        if !cleaned.title.is_empty() && !cleaned.artist.is_empty() {
            if let Some(exact) = self.fetch_exact_get(cleaned).await {
                if exact
                    .synced_lyrics
                    .as_deref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
                    || exact.instrumental
                {
                    return Some(exact);
                }
                if exact
                    .plain_lyrics
                    .as_deref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
                {
                    best = Some(exact);
                }
            }
        }

        let q1 = if cleaned.search_query.is_empty() {
            cleaned.title.clone()
        } else {
            cleaned.search_query.clone()
        };
        let mut queries = vec![q1];
        if !cleaned.fallback_search_query.is_empty()
            && !queries.contains(&cleaned.fallback_search_query)
        {
            queries.push(cleaned.fallback_search_query.clone());
        }

        for q in queries {
            if q.is_empty() {
                continue;
            }
            let candidates = self.fetch_search(&q).await;
            if let Some(picked) =
                pick_best_candidate(&candidates, &cleaned.title, &cleaned.artist, cleaned.duration_sec)
            {
                if picked
                    .synced_lyrics
                    .as_deref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
                {
                    return Some(picked);
                }
                if best.is_none() {
                    best = Some(picked);
                }
                if best.as_ref().map(|b| b.instrumental).unwrap_or(false) {
                    break;
                }
            }
        }

        best
    }

    async fn fetch_exact_get(&self, cleaned: &CleanedTrackMetadata) -> Option<LrcLibRecord> {
        let mut params = vec![
            ("track_name", cleaned.title.clone()),
            ("artist_name", cleaned.artist.clone()),
        ];
        if !cleaned.album.is_empty() {
            params.push(("album_name", cleaned.album.clone()));
        }
        if cleaned.duration_sec > 0 {
            params.push(("duration", cleaned.duration_sec.to_string()));
        }

        let res = self
            .client
            .get(format!("{LRCLIB_BASE}/api/get"))
            .timeout(Duration::from_secs(10))
            .header("Accept", "application/json")
            .query(&params)
            .send()
            .await
            .ok()?;

        if !res.status().is_success() {
            return None;
        }
        res.json::<LrcLibRecord>().await.ok()
    }

    async fn fetch_search(&self, query: &str) -> Vec<LrcLibRecord> {
        let Ok(res) = self
            .client
            .get(format!("{LRCLIB_BASE}/api/search"))
            .timeout(Duration::from_secs(10))
            .header("Accept", "application/json")
            .query(&[("q", query)])
            .send()
            .await
        else {
            return Vec::new();
        };

        if !res.status().is_success() {
            return Vec::new();
        }
        res.json::<Vec<LrcLibRecord>>().await.unwrap_or_default()
    }

    fn emit_state(&self, state: &LyricsState) {
        if let Some(win) = self.app.get_webview_window("main") {
            let _ = win.emit("lyrics:state", state);
        }
    }
}

fn build_state_from_record(
    track_key: &str,
    title: &str,
    artist: &str,
    record: &LrcLibRecord,
    offset_ms: i64,
    is_manual_override: bool,
) -> LyricsState {
    let synced = record
        .synced_lyrics
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string());
    let plain = record
        .plain_lyrics
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string());

    let status = if synced.is_some() {
        LyricsStatus::Synced
    } else if record.instrumental {
        LyricsStatus::Instrumental
    } else if plain.is_some() {
        LyricsStatus::Plain
    } else {
        LyricsStatus::NotFound
    };

    let is_japanese = is_japanese_text(synced.as_deref().or(plain.as_deref()).unwrap_or(""));
    LyricsState {
        track_key: track_key.to_string(),
        clean_title: title.to_string(),
        clean_artist: artist.to_string(),
        status,
        synced_lyrics: synced,
        plain_lyrics: plain,
        instrumental: record.instrumental,
        offset_ms,
        is_manual_override,
        matched_record: Some(record.clone()),
        is_japanese,
        japanese_lines: HashMap::new(),
        translations: HashMap::new(),
        translation_lang: None,
        translation_loading: false,
        error_message: None,
    }
}

fn build_not_found_state(track_key: &str, title: &str, artist: &str, offset_ms: i64) -> LyricsState {
    LyricsState {
        track_key: track_key.to_string(),
        clean_title: title.to_string(),
        clean_artist: artist.to_string(),
        status: LyricsStatus::NotFound,
        offset_ms,
        ..Default::default()
    }
}

fn save_json<T: Serialize>(path: &PathBuf, data: &T) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(data) {
        let _ = fs::write(path, json);
    }
}
