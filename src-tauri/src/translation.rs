use crate::types::unix_ms_now;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use wana_kana::ConvertJapanese;

const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";
const TRANSLATE_TIMEOUT_SECS: u64 = 10;
const MAX_CHUNK_CHARS: usize = 4000;
const MAX_CHUNK_LINES: usize = 25;
const COOLDOWN_429_MS: i64 = 60_000;
const MAX_CACHE_ENTRIES: usize = 300;

fn enhanced_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>").unwrap())
}

fn non_romaji_stopwords_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:the|and|you|that|with|have|this|from|your|they|what|when|will|just|like|know|love|want|been|were|there|where|about|would|could|should|don't|can't|won't|i'm|you're|we're|it's|aku|kamu|yang|tidak|bisa|dari|untuk|dengan|dalam|kita|akan|sudah|juga|tapi|kalau|bukan|hanya|semua|selalu|hati|cinta|dirimu|bersama|mereka)\b").unwrap()
    })
}

fn jp_romaji_vocab_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(?:watashi|anata|kimi|boku|ore|sono|kono|ano|kara|kedo|dakedo|nani|naze|doushite|itsumo|zutto|kitto|motto|sotto|kokoro|sekai|mirai|namida|yume|sora|hikari|kaze|suki|kirai|arigatou|sayonara|gomen|onegai|desu|masu|deshou|janai|datte|dakara|sore|kore|are|koko|soko|doko|ima|ashita|kinou|hitori|futari|minna|wo|wa)\b").unwrap()
    })
}

fn has_jp_kana(text: &str) -> bool {
    text.chars()
        .any(|c| ('\u{3040}'..='\u{309F}').contains(&c) || ('\u{30A0}'..='\u{30FF}').contains(&c))
}

fn has_jp_or_cjk(text: &str) -> bool {
    has_jp_kana(text)
        || text
            .chars()
            .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c) || ('\u{3400}'..='\u{4DBF}').contains(&c))
}

pub fn normalize_lang_code(code: Option<&str>) -> String {
    let Some(raw) = code else {
        return String::new();
    };
    let base = raw
        .trim()
        .to_ascii_lowercase()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_string();
    if base == "in" {
        "id".to_string()
    } else {
        base
    }
}

fn ratio_converted_to_hiragana(sample: &str) -> f64 {
    let mut total_chars = 0usize;
    let mut kana_chars = 0usize;
    for raw_word in sample.split_whitespace() {
        let word: String = raw_word.chars().filter(|c| c.is_ascii_alphabetic()).collect();
        if word.is_empty() {
            continue;
        }
        let converted = word.to_hiragana();
        for c in converted.chars() {
            if ('\u{3040}'..='\u{309F}').contains(&c) {
                kana_chars += 1;
                total_chars += 1;
            } else if c.is_ascii_alphabetic() {
                total_chars += 1;
            }
        }
    }
    if total_chars == 0 {
        return 0.0;
    }
    kana_chars as f64 / total_chars as f64
}

pub fn looks_like_japanese_romaji(lines: &[String]) -> bool {
    let joined = lines.join(" ");
    if joined.is_empty() || has_jp_or_cjk(&joined) {
        return false;
    }
    if non_romaji_stopwords_re().find_iter(&joined).count() >= 2 {
        return false;
    }
    if jp_romaji_vocab_re().find_iter(&joined).count() < 2 {
        return false;
    }
    ratio_converted_to_hiragana(&joined) >= 0.92
}

#[derive(Debug, Clone)]
struct UniqueLineGroup {
    unique_index: usize,
    text: String,
    target_indices: Vec<usize>,
}

struct ProviderResponse {
    text: String,
    detected_lang: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranslationCacheEntry {
    updated_at: i64,
    lines: HashMap<usize, String>,
}

pub struct TranslationService {
    cache_path: PathBuf,
    cache: Mutex<HashMap<String, TranslationCacheEntry>>,
    gtx_cooldown_until: Mutex<i64>,
    clients5_cooldown_until: Mutex<i64>,
}

impl TranslationService {
    pub fn new(app_data_dir: PathBuf) -> Self {
        let cache_path = app_data_dir.join("translations-cache.json");
        let cache: HashMap<String, TranslationCacheEntry> = fs::read_to_string(&cache_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        Self {
            cache_path,
            cache: Mutex::new(cache),
            gtx_cooldown_until: Mutex::new(0),
            clients5_cooldown_until: Mutex::new(0),
        }
    }

    pub fn has_cache(&self, cache_key: &str, target_lang: &str) -> bool {
        let full_key = format!("v4::{cache_key}::{target_lang}");
        self.cache
            .lock()
            .map(|c| c.contains_key(&full_key))
            .unwrap_or(false)
    }

    pub async fn translate_lines(
        &self,
        client: &reqwest::Client,
        cache_key: &str,
        lines: &[String],
        target_lang: &str,
    ) -> HashMap<usize, String> {
        let full_key = format!("v4::{cache_key}::{target_lang}");
        if let Ok(mut cache) = self.cache.lock() {
            if let Some(entry) = cache.get_mut(&full_key) {
                entry.updated_at = unix_ms_now();
                return entry.lines.clone();
            }
        }

        let mut group_by_text: HashMap<String, usize> = HashMap::new();
        let mut unique_groups: Vec<UniqueLineGroup> = Vec::new();

        for (i, line) in lines.iter().enumerate() {
            let clean = enhanced_tag_re()
                .replace_all(line, "")
                .replace(['\r', '\n'], " ")
                .trim()
                .to_string();
            if clean.is_empty()
                || clean
                    .chars()
                    .all(|c| c.is_whitespace() || matches!(c, '•' | '♪' | '♫' | '-' | '~' | '.'))
            {
                continue;
            }
            if let Some(&idx) = group_by_text.get(&clean) {
                unique_groups[idx].target_indices.push(i);
            } else {
                let idx = unique_groups.len();
                group_by_text.insert(clean.clone(), idx);
                unique_groups.push(UniqueLineGroup {
                    unique_index: idx,
                    text: clean,
                    target_indices: vec![i],
                });
            }
        }

        if unique_groups.is_empty() {
            return HashMap::new();
        }

        let norm_target = normalize_lang_code(Some(target_lang));
        let sample_texts: Vec<String> = unique_groups.iter().take(12).map(|g| g.text.clone()).collect();
        let is_romaji = looks_like_japanese_romaji(&sample_texts);
        let is_japanese_script = has_jp_kana(&sample_texts.join(" "));

        if norm_target == "ja" && (is_japanese_script || is_romaji) {
            self.set_cache_entry(full_key, HashMap::new());
            return HashMap::new();
        }

        let mut source_lang = if is_romaji || is_japanese_script {
            "ja"
        } else {
            "auto"
        };
        let payload_groups: Vec<UniqueLineGroup> = if is_romaji {
            unique_groups
                .iter()
                .map(|g| UniqueLineGroup {
                    unique_index: g.unique_index,
                    text: g.text.to_hiragana(),
                    target_indices: g.target_indices.clone(),
                })
                .collect()
        } else {
            unique_groups.clone()
        };

        let (mut translated_by_unique, detected_lang) = self
            .translate_all_chunks(client, &payload_groups, source_lang, target_lang)
            .await;

        if source_lang == "auto"
            && detected_lang
                .as_deref()
                .map(|d| normalize_lang_code(Some(d)) == norm_target)
                .unwrap_or(false)
        {
            self.set_cache_entry(full_key, HashMap::new());
            return HashMap::new();
        }

        if !is_romaji && norm_target != "ja" {
            let unchanged = unique_groups
                .iter()
                .filter(|g| {
                    translated_by_unique
                        .get(&g.unique_index)
                        .map(|o| o.to_lowercase().trim() == g.text.to_lowercase().trim())
                        .unwrap_or(true)
                })
                .count();

            if (unchanged as f64 / unique_groups.len() as f64) >= 0.7
                && !has_jp_or_cjk(&sample_texts.join(" "))
                && looks_like_japanese_romaji(&sample_texts)
            {
                source_lang = "ja";
                let jp_groups: Vec<UniqueLineGroup> = unique_groups
                    .iter()
                    .map(|g| UniqueLineGroup {
                        unique_index: g.unique_index,
                        text: g.text.to_hiragana(),
                        target_indices: g.target_indices.clone(),
                    })
                    .collect();
                let (second_out, _) = self
                    .translate_all_chunks(client, &jp_groups, source_lang, target_lang)
                    .await;
                translated_by_unique = second_out;
            }
        }

        let mut clean_result = HashMap::new();
        for g in &unique_groups {
            let Some(tr) = translated_by_unique.get(&g.unique_index) else {
                continue;
            };
            if tr.to_lowercase().trim() == g.text.to_lowercase().trim() {
                continue;
            }
            if source_lang == "ja" && norm_target != "ja" && has_jp_kana(tr) {
                continue;
            }
            for &orig_idx in &g.target_indices {
                clean_result.insert(orig_idx, tr.clone());
            }
        }

        if !clean_result.is_empty() {
            self.set_cache_entry(full_key, clean_result.clone());
        }
        clean_result
    }

    async fn translate_all_chunks(
        &self,
        client: &reqwest::Client,
        groups: &[UniqueLineGroup],
        source_lang: &str,
        target_lang: &str,
    ) -> (HashMap<usize, String>, Option<String>) {
        let mut chunks: Vec<Vec<UniqueLineGroup>> = Vec::new();
        let mut current: Vec<UniqueLineGroup> = Vec::new();
        let mut current_len = 0usize;

        for g in groups {
            let len = g.text.len() + 1;
            if !current.is_empty()
                && (current.len() >= MAX_CHUNK_LINES || current_len + len > MAX_CHUNK_CHARS)
            {
                chunks.push(current);
                current = Vec::new();
                current_len = 0;
            }
            current.push(g.clone());
            current_len += len;
        }
        if !current.is_empty() {
            chunks.push(current);
        }

        let mut out = HashMap::new();
        let mut detected_lang: Option<String> = None;
        let norm_target = normalize_lang_code(Some(target_lang));

        for chunk in chunks {
            let chunk_detected = self
                .translate_chunk_safe(client, &chunk, source_lang, target_lang, &mut out)
                .await;
            if detected_lang.is_none() && chunk_detected.is_some() {
                detected_lang = chunk_detected;
                if source_lang == "auto"
                    && normalize_lang_code(detected_lang.as_deref()) == norm_target
                {
                    break;
                }
            }
        }

        (out, detected_lang)
    }

    fn translate_chunk_safe<'a>(
        &'a self,
        client: &'a reqwest::Client,
        chunk: &'a [UniqueLineGroup],
        source_lang: &'a str,
        target_lang: &'a str,
        out: &'a mut HashMap<usize, String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async move {
            if chunk.is_empty() {
                return None;
            }
            let payload_text = chunk
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let response = self
                .request_translate(client, &payload_text, source_lang, target_lang)
                .await?;

            if source_lang == "auto"
                && response
                    .detected_lang
                    .as_deref()
                    .map(|d| normalize_lang_code(Some(d)) == normalize_lang_code(Some(target_lang)))
                    .unwrap_or(false)
            {
                return response.detected_lang;
            }

            let split_lines: Vec<&str> = response.text.lines().collect();
            if split_lines.len() == chunk.len() {
                for (i, line) in split_lines.iter().enumerate() {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        out.insert(chunk[i].unique_index, trimmed.to_string());
                    }
                }
                return response.detected_lang;
            }

            if chunk.len() == 1 {
                let single = response.text.replace(['\r', '\n'], " ").trim().to_string();
                if !single.is_empty() {
                    out.insert(chunk[0].unique_index, single);
                }
                return response.detected_lang;
            }

            let mid = (chunk.len() + 1) / 2;
            let d1 = self
                .translate_chunk_safe(client, &chunk[..mid], source_lang, target_lang, out)
                .await;
            let d2 = self
                .translate_chunk_safe(client, &chunk[mid..], source_lang, target_lang, out)
                .await;
            d1.or(d2)
        })
    }

    async fn request_translate(
        &self,
        client: &reqwest::Client,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Option<ProviderResponse> {
        let now = unix_ms_now();
        let gtx_cd = *self.gtx_cooldown_until.lock().unwrap();
        let c5_cd = *self.clients5_cooldown_until.lock().unwrap();

        let mut providers = Vec::new();
        if now >= gtx_cd {
            providers.push("gtx");
        }
        if now >= c5_cd {
            providers.push("clients5");
        }
        if providers.is_empty() {
            providers.push(if gtx_cd <= c5_cd { "gtx" } else { "clients5" });
        }

        for provider in providers {
            let res = if provider == "gtx" {
                self.request_gtx_post(client, text, source_lang, target_lang)
                    .await
            } else {
                self.request_clients5_post(client, text, source_lang, target_lang)
                    .await
            };

            match res {
                Ok(ok) => return Some(ok),
                Err(429) => {
                    let until = unix_ms_now() + COOLDOWN_429_MS;
                    if provider == "gtx" {
                        *self.gtx_cooldown_until.lock().unwrap() = until;
                    } else {
                        *self.clients5_cooldown_until.lock().unwrap() = until;
                    }
                }
                Err(_) => {}
            }
        }
        None
    }

    async fn request_gtx_post(
        &self,
        client: &reqwest::Client,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<ProviderResponse, u16> {
        let res = client
            .post("https://translate.googleapis.com/translate_a/single")
            .timeout(Duration::from_secs(TRANSLATE_TIMEOUT_SECS))
            .header("User-Agent", BROWSER_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[("client", "gtx"), ("sl", source_lang), ("tl", target_lang), ("dt", "t")])
            .form(&[("q", text)])
            .send()
            .await
            .map_err(|_| 0u16)?;

        if res.status().as_u16() == 429 {
            return Err(429);
        }
        if !res.status().is_success() {
            return Err(res.status().as_u16());
        }

        let data: Value = res.json().await.map_err(|_| 0u16)?;
        let mut joined = String::new();
        if let Some(arr) = data.get(0).and_then(|v| v.as_array()) {
            for seg in arr {
                if let Some(s) = seg.get(0).and_then(|v| v.as_str()) {
                    joined.push_str(s);
                }
            }
        }
        let detected_lang = data.get(2).and_then(|v| v.as_str()).map(|s| s.to_string());
        Ok(ProviderResponse {
            text: joined,
            detected_lang,
        })
    }

    async fn request_clients5_post(
        &self,
        client: &reqwest::Client,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<ProviderResponse, u16> {
        let res = client
            .post("https://clients5.google.com/translate_a/t")
            .timeout(Duration::from_secs(TRANSLATE_TIMEOUT_SECS))
            .header("User-Agent", BROWSER_USER_AGENT)
            .header("Accept", "application/json")
            .query(&[
                ("client", "dict-chrome-ex"),
                ("sl", source_lang),
                ("tl", target_lang),
            ])
            .form(&[("q", text)])
            .send()
            .await
            .map_err(|_| 0u16)?;

        if res.status().as_u16() == 429 {
            return Err(429);
        }
        if !res.status().is_success() {
            return Err(res.status().as_u16());
        }

        let data: Value = res.json().await.map_err(|_| 0u16)?;
        if let Some(arr) = data.as_array() {
            if !arr.is_empty() && arr.iter().all(|v| v.is_string()) {
                let joined = arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                return Ok(ProviderResponse {
                    text: joined,
                    detected_lang: None,
                });
            }
            if let Some(first) = arr.first() {
                if let Some(inner) = first.as_array() {
                    if let Some(text) = inner.first().and_then(|v| v.as_str()) {
                        let detected = inner.get(1).and_then(|v| v.as_str()).map(|s| s.to_string());
                        return Ok(ProviderResponse {
                            text: text.to_string(),
                            detected_lang: detected,
                        });
                    }
                }
            }
        }

        Ok(ProviderResponse {
            text: String::new(),
            detected_lang: None,
        })
    }

    fn set_cache_entry(&self, key: String, lines: HashMap<usize, String>) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(
                key,
                TranslationCacheEntry {
                    updated_at: unix_ms_now(),
                    lines,
                },
            );
            if cache.len() > MAX_CACHE_ENTRIES {
                let mut keys: Vec<(String, i64)> =
                    cache.iter().map(|(k, v)| (k.clone(), v.updated_at)).collect();
                keys.sort_by_key(|(_, ts)| *ts);
                let to_remove = cache.len() - MAX_CACHE_ENTRIES;
                for (k, _) in keys.into_iter().take(to_remove) {
                    cache.remove(&k);
                }
            }
            if let Ok(json) = serde_json::to_string(&*cache) {
                if let Some(parent) = self.cache_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(&self.cache_path, json);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_lang_codes_and_detects_romaji() {
        assert_eq!(normalize_lang_code(Some("in-ID")), "id");
        assert_eq!(normalize_lang_code(Some("EN_US")), "en");
        assert!(looks_like_japanese_romaji(&[
            "watashi wo ugokasu kemono".to_string(),
            "kimi no koto ga suki da".to_string(),
            "kokoro no naka ni hikari ga aru".to_string()
        ]));
        assert!(!looks_like_japanese_romaji(&[
            "CAUSE YOU KNOW IT'S NOT WHAT I BELIEVE".to_string(),
            "CAN'T HELP BUT THINK THAT IT SHOULD'VE BEEN ME".to_string()
        ]));
        assert!(!looks_like_japanese_romaji(&[
            "And can you hear the sound of hysteria".to_string(),
            "Welcome to a new kind of tension".to_string(),
            "Television dreams of tomorrow".to_string()
        ]));
        assert!(!looks_like_japanese_romaji(&[
            "Sampaikan mereka bara dan suara".to_string(),
            "Lepaskan rantai yang membelenggu".to_string(),
            "Aku ga tau ni".to_string()
        ]));
    }
}
