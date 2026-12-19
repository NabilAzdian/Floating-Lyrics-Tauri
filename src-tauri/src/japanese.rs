use crate::types::{unix_ms_now, JapaneseLineData};
use lindera::dictionary::load_dictionary;
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use wana_kana::ConvertJapanese;

const MAX_CACHE_ENTRIES: usize = 300;
const IDLE_UNLOAD_SECS: u64 = 25;

fn modern_reading_override(surface: &str) -> Option<&'static str> {
    match surface {
        "獣" => Some("ケモノ"),
        "一人" => Some("ヒトリ"),
        "一人きり" => Some("ヒトリキリ"),
        "二人" => Some("フタリ"),
        "二人きり" => Some("フタリキリ"),
        "明日" => Some("アシタ"),
        "今日" => Some("キョウ"),
        "昨日" => Some("キノウ"),
        "今" => Some("イマ"),
        "大人" => Some("オトナ"),
        "子供" => Some("コドモ"),
        "私" => Some("ワタシ"),
        "僕" => Some("ボク"),
        "君" => Some("キミ"),
        "誰" => Some("ダレ"),
        "何" => Some("ナニ"),
        "何処" => Some("ドコ"),
        "何故" => Some("ナゼ"),
        "何時" => Some("イツ"),
        "体" | "身体" => Some("カラダ"),
        "心" => Some("ココロ"),
        "瞳" => Some("ヒトミ"),
        "涙" => Some("ナミダ"),
        "声" => Some("コエ"),
        "手" => Some("テ"),
        "目" => Some("メ"),
        "指" => Some("ユビ"),
        "胸" => Some("ムネ"),
        "息" => Some("イキ"),
        "命" => Some("イノチ"),
        "傷" => Some("キズ"),
        "空" => Some("ソラ"),
        "海" => Some("ウミ"),
        "星" => Some("ホシ"),
        "月" => Some("ツキ"),
        "風" => Some("カゼ"),
        "雨" => Some("アメ"),
        "雪" => Some("ユキ"),
        "花" => Some("ハナ"),
        "夢" => Some("ユメ"),
        "愛" => Some("アイ"),
        "恋" => Some("コイ"),
        "歌" | "唄" => Some("ウタ"),
        "闇" => Some("ヤミ"),
        "光" => Some("ヒカリ"),
        "影" => Some("カゲ"),
        "色" => Some("イロ"),
        "音" => Some("オト"),
        "時" => Some("トキ"),
        "日々" => Some("ヒビ"),
        "人々" => Some("ヒトビト"),
        "時々" => Some("トキドキ"),
        _ => None,
    }
}

fn is_kana_char(c: char) -> bool {
    ('\u{3040}'..='\u{309F}').contains(&c) || ('\u{30A0}'..='\u{30FF}').contains(&c)
}

fn is_kanji_char(c: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&c)
        || ('\u{3400}'..='\u{4DBF}').contains(&c)
        || c == '\u{3005}'
}

fn is_jp_char(c: char) -> bool {
    is_kana_char(c) || is_kanji_char(c)
}

pub fn is_japanese_text(text: &str) -> bool {
    text.chars().any(is_kana_char)
}

fn has_kanji(text: &str) -> bool {
    text.chars().any(is_kanji_char)
}

fn has_jp(text: &str) -> bool {
    text.chars().any(is_jp_char)
}

fn is_small_kana_or_choon(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|c| {
            matches!(
                c,
                'ぁ' | 'ぃ'
                    | 'ぅ'
                    | 'ぇ'
                    | 'ぉ'
                    | 'ゃ'
                    | 'ゅ'
                    | 'ょ'
                    | 'っ'
                    | 'ゎ'
                    | 'ァ'
                    | 'ィ'
                    | 'ゥ'
                    | 'ェ'
                    | 'ォ'
                    | 'ャ'
                    | 'ュ'
                    | 'ョ'
                    | 'ッ'
                    | 'ヮ'
                    | 'ー'
            )
        })
}

fn is_opening_punct(text: &str) -> bool {
    matches!(
        text,
        "(" | "[" | "{" | "「" | "『" | "【" | "（" | "“" | "‘" | "《" | "〈"
    )
}

fn enhanced_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>").unwrap())
}

fn pre_segment_vowel_echo(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 4);
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        out.push(ch);
        if matches!(
            ch,
            'あ' | 'い' | 'う' | 'え' | 'お' | 'ア' | 'イ' | 'ウ' | 'エ' | 'オ'
        ) {
            let mut j = i + 1;
            let mut has_small = false;
            while j < chars.len()
                && matches!(
                    chars[j],
                    'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ'
                )
            {
                out.push(chars[j]);
                has_small = true;
                j += 1;
            }
            if has_small && j < chars.len() {
                let next = chars[j];
                if !next.is_whitespace()
                    && !matches!(
                        next,
                        '、' | '。' | '！' | '？' | ',' | '.' | '!' | '?' | '）' | '」' | '』' | '】' | ')'
                    )
                {
                    out.push(' ');
                }
            }
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

#[derive(Debug, Clone)]
struct SimpleToken {
    surface: String,
    pos: String,
    pos_detail_1: String,
    basic_form: String,
    reading: Option<String>,
}

fn merge_compound_tokens(tokens: Vec<SimpleToken>) -> Vec<SimpleToken> {
    let mut merged = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        if i + 1 < tokens.len() {
            let combined = format!("{}{}", tokens[i].surface, tokens[i + 1].surface);
            if combined == "一人" || combined == "二人" {
                let reading = if combined == "一人" {
                    "ヒトリ"
                } else {
                    "フタリ"
                };
                merged.push(SimpleToken {
                    surface: combined.clone(),
                    pos: "名詞".to_string(),
                    pos_detail_1: String::new(),
                    basic_form: combined,
                    reading: Some(reading.to_string()),
                });
                i += 2;
                continue;
            }
        }
        merged.push(tokens[i].clone());
        i += 1;
    }
    merged
}

fn should_attach_to_previous(token: &SimpleToken, prev: &SimpleToken) -> bool {
    if is_small_kana_or_choon(&token.surface) {
        return true;
    }
    if token.pos == "記号" {
        return !is_opening_punct(&token.surface);
    }
    if token.pos_detail_1 == "接尾" || token.pos_detail_1 == "非自立" {
        return true;
    }
    if token.pos == "助詞" && token.pos_detail_1 == "接続助詞" {
        return true;
    }
    if token.pos == "動詞" && token.pos_detail_1 == "接尾" {
        return true;
    }
    if token.pos == "助動詞" {
        if (token.basic_form == "だ" || token.basic_form == "です") && prev.pos != "助動詞" {
            return false;
        }
        return true;
    }
    false
}

fn effective_reading(token: &SimpleToken) -> Option<&str> {
    if let Some(ov) = modern_reading_override(&token.surface) {
        return Some(ov);
    }
    token.reading.as_deref().filter(|r| !r.is_empty() && *r != "*")
}

fn token_to_kana_piece(token: &SimpleToken) -> String {
    if token.surface.is_empty() {
        return String::new();
    }
    if has_kanji(&token.surface) {
        if let Some(reading) = effective_reading(token) {
            return reading.to_hiragana();
        }
    }
    token.surface.clone()
}

fn token_to_romaji_source(token: &SimpleToken) -> (bool, String) {
    if token.surface.is_empty() {
        return (false, String::new());
    }
    if token.pos == "助詞" {
        if token.surface == "は" {
            return (true, "ワ".to_string());
        }
        if token.surface == "へ" {
            return (true, "エ".to_string());
        }
        if token.surface == "を" {
            return (true, "オ".to_string());
        }
    }
    if has_jp(&token.surface) {
        let src = effective_reading(token).unwrap_or(&token.surface).to_string();
        return (true, src);
    }
    (false, token.surface.clone())
}

fn normalize_punctuation_for_romaji(text: &str) -> String {
    text.replace('。', ".")
        .replace('、', ",")
        .replace('！', "!")
        .replace('？', "?")
        .replace(['「', '」'], "\"")
        .replace(['『', '』'], "'")
        .replace('（', "(")
        .replace('）', ")")
        .replace(['〜', '～'], "~")
        .replace('・', " ")
}

fn group_to_romaji(group: &[SimpleToken]) -> String {
    let mut out = String::new();
    let mut jp_buf = String::new();

    for token in group {
        let (is_jp, text) = token_to_romaji_source(token);
        if is_jp {
            jp_buf.push_str(&text);
        } else {
            if !jp_buf.is_empty() {
                out.push_str(&jp_buf.to_romaji());
                jp_buf.clear();
            }
            out.push_str(&text);
        }
    }
    if !jp_buf.is_empty() {
        out.push_str(&jp_buf.to_romaji());
    }

    normalize_punctuation_for_romaji(&out).trim().to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct JapaneseCacheEntry {
    updated_at: i64,
    lines: HashMap<usize, JapaneseLineData>,
}

struct SegmenterSlot {
    segmenter: Option<Segmenter>,
    last_used: Instant,
}

pub struct JapaneseService {
    slot: Arc<Mutex<SegmenterSlot>>,
    cache_path: PathBuf,
    cache: Mutex<HashMap<String, JapaneseCacheEntry>>,
}

impl JapaneseService {
    pub fn new(app_data_dir: PathBuf) -> Self {
        let cache_path = app_data_dir.join("japanese-cache.json");
        let cache: HashMap<String, JapaneseCacheEntry> = fs::read_to_string(&cache_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        let slot = Arc::new(Mutex::new(SegmenterSlot {
            segmenter: None,
            last_used: Instant::now(),
        }));

        // Idle unloader checks every 10s and drops Lindera segmenter after 25s of inactivity
        let slot_weak = Arc::downgrade(&slot);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(10));
            let Some(strong) = slot_weak.upgrade() else {
                break;
            };
            let dropped = {
                if let Ok(mut guard) = strong.lock() {
                    if guard.segmenter.is_some()
                        && guard.last_used.elapsed() >= Duration::from_secs(IDLE_UNLOAD_SECS)
                    {
                        guard.segmenter = None;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            };
            if dropped {
                crate::memory::trim_working_set();
            }
        });

        Self {
            slot,
            cache_path,
            cache: Mutex::new(cache),
        }
    }

    pub fn convert_lines(&self, cache_key: &str, lines: &[String]) -> HashMap<usize, JapaneseLineData> {
        let full_key = format!("v2::{cache_key}");
        if let Ok(mut cache_guard) = self.cache.lock() {
            if let Some(entry) = cache_guard.get_mut(&full_key) {
                entry.updated_at = unix_ms_now();
                return entry.lines.clone();
            }
        }

        let mut slot_guard = match self.slot.lock() {
            Ok(g) => g,
            Err(_) => return HashMap::new(),
        };
        if slot_guard.segmenter.is_none() {
            let Ok(dictionary) = load_dictionary("embedded://ipadic") else {
                return HashMap::new();
            };
            slot_guard.segmenter = Some(Segmenter::new(Mode::Normal, dictionary, None));
        }
        slot_guard.last_used = Instant::now();

        let Some(ref segmenter) = slot_guard.segmenter else {
            return HashMap::new();
        };

        let mut result = HashMap::new();
        for (i, line) in lines.iter().enumerate() {
            let cleaned = enhanced_tag_re().replace_all(line, "").trim().to_string();
            if cleaned.is_empty() || !has_jp(&cleaned) {
                continue;
            }
            result.insert(i, Self::convert_single_line(segmenter, &cleaned));
        }
        drop(slot_guard);

        self.set_cache_entry(full_key, result.clone());
        result
    }

    fn convert_single_line(segmenter: &Segmenter, text: &str) -> JapaneseLineData {
        let pre_segmented = pre_segment_vowel_echo(text);
        let Ok(mut raw_tokens) = segmenter.segment(std::borrow::Cow::Borrowed(&pre_segmented)) else {
            return JapaneseLineData {
                kana: text.to_string(),
                romaji: text.to_romaji(),
                kana_words: vec![text.to_string()],
                romaji_words: vec![text.to_romaji()],
            };
        };

        let mut simple_tokens = Vec::with_capacity(raw_tokens.len());
        for tok in raw_tokens.iter_mut() {
            let surface = tok.surface.as_ref().to_string();
            let details = tok.details();
            let pos = details.first().map(|s| s.to_string()).unwrap_or_default();
            let pos_detail_1 = details.get(1).map(|s| s.to_string()).unwrap_or_default();
            let basic_form = details.get(6).map(|s| s.to_string()).unwrap_or_default();
            let reading = details.get(7).map(|s| s.to_string());
            simple_tokens.push(SimpleToken {
                surface,
                pos,
                pos_detail_1,
                basic_form,
                reading,
            });
        }

        let tokens = merge_compound_tokens(simple_tokens);
        let mut groups: Vec<Vec<SimpleToken>> = Vec::new();

        for token in tokens {
            if token.surface.is_empty() || token.surface.chars().all(|c| c.is_whitespace()) {
                continue;
            }
            let attach = groups
                .last()
                .and_then(|g| g.last())
                .map(|prev| should_attach_to_previous(&token, prev))
                .unwrap_or(false);

            if attach {
                if let Some(last_group) = groups.last_mut() {
                    last_group.push(token);
                }
            } else {
                groups.push(vec![token]);
            }
        }

        let mut kana_words = Vec::with_capacity(groups.len());
        let mut romaji_words = Vec::with_capacity(groups.len());

        for group in &groups {
            let kana_word: String = group.iter().map(token_to_kana_piece).collect();
            let romaji_word = group_to_romaji(group);
            if kana_word.is_empty() && romaji_word.is_empty() {
                continue;
            }
            kana_words.push(if kana_word.is_empty() {
                romaji_word.clone()
            } else {
                kana_word
            });
            romaji_words.push(if romaji_word.is_empty() {
                kana_words.last().cloned().unwrap_or_default()
            } else {
                romaji_word
            });
        }

        JapaneseLineData {
            kana: kana_words.join(" ").trim().to_string(),
            romaji: romaji_words.join(" ").trim().to_string(),
            kana_words,
            romaji_words,
        }
    }

    fn set_cache_entry(&self, key: String, lines: HashMap<usize, JapaneseLineData>) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(
                key,
                JapaneseCacheEntry {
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
    fn converts_modern_readings_and_vowel_echo() {
        let svc = JapaneseService::new(std::env::temp_dir().join("fl-test-jp"));
        let lines = vec![
            "私を動かす獣".to_string(),
            "一人きりの夜".to_string(),
            "あぁどうしようもなく悲しい".to_string(),
        ];
        let out = svc.convert_lines("test-track", &lines);
        assert!(out[&0].romaji.contains("kemono"), "got: {}", out[&0].romaji);
        assert!(out[&1].romaji.contains("hitorikiri"), "got: {}", out[&1].romaji);
        assert!(out[&2].romaji.contains("dou shiyou"), "got: {}", out[&2].romaji);
    }
}
