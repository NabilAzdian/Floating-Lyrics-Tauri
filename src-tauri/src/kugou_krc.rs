use crate::lyrics_matcher::{similarity, MAX_DURATION_DIFF_SEC};
use crate::types::LrcLibRecord;
use base64::Engine;
use flate2::read::ZlibDecoder;
use regex::Regex;
use serde::Deserialize;
use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

const KUGOU_SONG_SEARCH_URLS: [&str; 2] = [
    "https://mobileservice.kugou.com/api/v3/search/song",
    "http://mobileservice.kugou.com/api/v3/search/song",
];
const KUGOU_KRC_SEARCH_URL: &str = "https://krcs.kugou.com/search";
const KUGOU_KRC_DOWNLOAD_URL: &str = "https://krcs.kugou.com/download";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

const KRC_KEY: [u8; 16] = [
    64, 71, 97, 119, 94, 50, 116, 71, 81, 54, 49, 45, 206, 210, 110, 105,
];

#[derive(Debug, Deserialize)]
struct KugouSongInfo {
    #[serde(default)]
    hash: Option<String>,
    #[serde(default)]
    songname: Option<String>,
    #[serde(default)]
    singername: Option<String>,
    #[serde(default)]
    album_name: Option<String>,
    #[serde(default)]
    duration: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct KugouSongSearchData {
    #[serde(default)]
    info: Vec<KugouSongInfo>,
}

#[derive(Debug, Deserialize)]
struct KugouSongSearchResponse {
    #[serde(default)]
    data: Option<KugouSongSearchData>,
}

#[derive(Debug, Deserialize)]
struct KugouCandidate {
    #[serde(default)]
    id: String,
    #[serde(default)]
    accesskey: String,
    #[serde(default)]
    song: Option<String>,
    #[serde(default)]
    singer: Option<String>,
    #[serde(default)]
    duration: Option<i64>,
    #[serde(default)]
    score: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct KugouKrcSearchResponse {
    #[serde(default)]
    candidates: Vec<KugouCandidate>,
}

#[derive(Debug, Deserialize)]
struct KugouKrcDownloadResponse {
    #[serde(default)]
    content: Option<String>,
}

struct KrcWordToken {
    start_ms: i64,
    end_ms: i64,
    text: String,
    had_trailing_space: bool,
}

fn format_lrc_timestamp(ms: i64) -> String {
    let clamped = ms.max(0);
    let minutes = clamped / 60_000;
    let seconds = (clamped % 60_000) / 1000;
    let millis = clamped % 1000;
    format!("{minutes:02}:{seconds:02}.{millis:03}")
}

fn krc_line_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\[(\d+),(\d+)\](.*)$").unwrap())
}

fn krc_word_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<(\d+),(\d+),\d+>([^<]*)").unwrap())
}

fn en_credit_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:lyrics?|composed|arranged|produced|mixed|mastered|written|vocals?|guitar|bass|drums?|engineered|recording)\s*(?:by)?\s*[:：]").unwrap()
    })
}

fn cjk_credit_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:作词|作曲|编曲|制作人|混音|母带|录音|和声|吉他|贝斯|鼓|弦乐|监制|出品|发行|统筹|企划|詞|曲|词)\s*[:：]").unwrap()
    })
}

fn opening_punct_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"^["'(\[\u{201c}\u{2018}\u{300c}\u{300e}\u{3010}\u{ff08}]+$"#).unwrap())
}

fn closing_punct_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"^["'),.!?;:\u{201d}\u{2019}\u{300d}\u{300f}\u{3011}\u{ff09}\u{3001}\u{3002}\u{ff01}\u{ff1f}]+$"#).unwrap()
    })
}

fn strip_tags_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[\[<]\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?[\]>]").unwrap())
}

fn needs_space_between(left: &str, right: &str) -> bool {
    let left_ok = left
        .chars()
        .last()
        .map(|c| c.is_ascii_alphanumeric() || matches!(c, '\'' | '"' | '.' | ',' | '!' | '?' | ')' | ']'))
        .unwrap_or(false);
    let right_ok = right
        .chars()
        .next()
        .map(|c| c.is_ascii_alphanumeric() || matches!(c, '\'' | '"' | '(' | '['))
        .unwrap_or(false);
    left_ok && right_ok
}

pub fn decode_krc_base64(b64: &str) -> Option<String> {
    if b64.is_empty() {
        return None;
    }
    let buf = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    if buf.len() < 5 || &buf[..4] != b"krc1" {
        return None;
    }
    let xored: Vec<u8> = buf[4..]
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ KRC_KEY[i & 15])
        .collect();
    let mut decoder = ZlibDecoder::new(&xored[..]);
    let mut out = String::new();
    decoder.read_to_string(&mut out).ok()?;
    Some(out)
}

pub fn convert_krc_to_enhanced_lrc(krc: &str, title_hint: Option<&str>) -> Option<String> {
    if krc.trim().is_empty() {
        return None;
    }

    let mut enhanced_lines = Vec::new();
    let mut line_index: i32 = -1;

    for raw_line in krc.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(caps) = krc_line_re().captures(trimmed) else {
            continue;
        };
        line_index += 1;

        let Ok(line_start_ms) = caps[1].parse::<i64>() else {
            continue;
        };
        let body = &caps[3];
        if body.is_empty() {
            continue;
        }

        let mut raw_tokens: Vec<KrcWordToken> = Vec::new();
        for wm in krc_word_re().captures_iter(body) {
            let Ok(offset_ms) = wm[1].parse::<i64>() else {
                continue;
            };
            let dur_ms = wm[2].parse::<i64>().unwrap_or(250).max(80);
            let raw_text = &wm[3];
            let clean = raw_text.trim();
            if clean.is_empty() {
                if let Some(prev) = raw_tokens.last_mut() {
                    prev.had_trailing_space = true;
                }
                continue;
            }
            let start_ms = line_start_ms + offset_ms;
            let had_trailing = raw_text.chars().last().map(|c| c.is_whitespace()).unwrap_or(false);
            raw_tokens.push(KrcWordToken {
                start_ms,
                end_ms: start_ms + dur_ms,
                text: clean.to_string(),
                had_trailing_space: had_trailing,
            });
        }

        if raw_tokens.is_empty() {
            continue;
        }

        let plain_line: String = raw_tokens
            .iter()
            .map(|t| {
                if t.had_trailing_space {
                    format!("{} ", t.text)
                } else {
                    t.text.clone()
                }
            })
            .collect::<String>()
            .trim()
            .to_string();

        if plain_line.is_empty()
            || en_credit_re().is_match(&plain_line)
            || cjk_credit_re().is_match(&plain_line)
        {
            continue;
        }

        if line_index == 0 && plain_line.contains(" - ") {
            if let Some((left, right)) = plain_line.split_once(" - ") {
                let is_header = match title_hint {
                    None | Some("") => true,
                    Some(hint) => similarity(left, hint) >= 0.5 || similarity(right, hint) >= 0.5,
                };
                if is_header {
                    continue;
                }
            }
        }

        let mut merged: Vec<KrcWordToken> = Vec::new();
        let mut pending_prefix = String::new();
        let mut pending_prefix_start: Option<i64> = None;

        for tok in raw_tokens {
            if opening_punct_re().is_match(&tok.text) {
                pending_prefix.push_str(&tok.text);
                if pending_prefix_start.is_none() {
                    pending_prefix_start = Some(tok.start_ms);
                }
                continue;
            }
            if closing_punct_re().is_match(&tok.text) {
                if let Some(prev) = merged.last_mut() {
                    prev.text.push_str(&tok.text);
                    prev.end_ms = prev.end_ms.max(tok.end_ms);
                    prev.had_trailing_space = prev.had_trailing_space || tok.had_trailing_space;
                    continue;
                }
            }
            let start_ms = pending_prefix_start
                .map(|p| p.min(tok.start_ms))
                .unwrap_or(tok.start_ms);
            merged.push(KrcWordToken {
                start_ms,
                end_ms: tok.end_ms,
                text: format!("{pending_prefix}{}", tok.text),
                had_trailing_space: tok.had_trailing_space,
            });
            pending_prefix.clear();
            pending_prefix_start = None;
        }

        if !pending_prefix.is_empty() {
            if let Some(last) = merged.last_mut() {
                last.text.push_str(&pending_prefix);
            }
        }
        if merged.is_empty() {
            continue;
        }

        let mut formatted_body = String::new();
        for i in 0..merged.len() {
            let w = &merged[i];
            formatted_body.push_str(&format!("<{}>{}", format_lrc_timestamp(w.start_ms), w.text));
            if let Some(next) = merged.get(i + 1) {
                if w.had_trailing_space || needs_space_between(&w.text, &next.text) {
                    formatted_body.push(' ');
                }
            }
        }
        if let Some(last) = merged.last() {
            formatted_body.push_str(&format!("<{}>", format_lrc_timestamp(last.end_ms)));
        }
        enhanced_lines.push(format!("[{}]{formatted_body}", format_lrc_timestamp(line_start_ms)));
    }

    if enhanced_lines.len() >= 3 {
        Some(enhanced_lines.join("\n"))
    } else {
        None
    }
}

async fn search_kugou_song_hash(
    client: &reqwest::Client,
    title: &str,
    artist: &str,
    duration_sec: i64,
) -> Option<KugouSongInfo> {
    let q1 = format!("{title} {artist}").trim().to_string();
    let q2 = title.trim().to_string();
    let mut queries = Vec::new();
    if !q1.is_empty() {
        queries.push(q1);
    }
    if !q2.is_empty() && !queries.contains(&q2) {
        queries.push(q2);
    }

    for query in queries {
        let mut items = Vec::new();
        for base_url in KUGOU_SONG_SEARCH_URLS {
            if let Ok(res) = client
                .get(base_url)
                .timeout(Duration::from_secs(6))
                .header("User-Agent", USER_AGENT)
                .query(&[
                    ("format", "json"),
                    ("keyword", query.as_str()),
                    ("page", "1"),
                    ("pagesize", "5"),
                ])
                .send()
                .await
            {
                if res.status().is_success() {
                    if let Ok(parsed) = res.json::<KugouSongSearchResponse>().await {
                        if let Some(data) = parsed.data {
                            if !data.info.is_empty() {
                                items = data.info;
                                break;
                            }
                        }
                    }
                }
            }
        }

        if items.is_empty() {
            continue;
        }

        let mut best: Option<KugouSongInfo> = None;
        let mut best_score = f64::NEG_INFINITY;

        for item in items {
            if item.hash.as_deref().unwrap_or("").is_empty() {
                continue;
            }
            let song_dur = item.duration.unwrap_or(0);
            let mut dur_diff = 0.0;
            if duration_sec > 0 && song_dur > 0 {
                dur_diff = (song_dur - duration_sec).abs() as f64;
                if dur_diff > MAX_DURATION_DIFF_SEC {
                    continue;
                }
            }
            let title_sim = if !title.is_empty() {
                similarity(item.songname.as_deref().unwrap_or(""), title)
            } else {
                1.0
            };
            if !title.is_empty() && title_sim < 0.45 {
                continue;
            }
            let artist_sim = if !artist.is_empty() {
                similarity(item.singername.as_deref().unwrap_or(""), artist)
            } else {
                0.5
            };
            let score = title_sim * 40.0 + artist_sim * 25.0 - dur_diff * 1.5;
            if score > best_score {
                best_score = score;
                best = Some(item);
            }
        }

        if best.is_some() {
            return best;
        }
    }

    None
}

fn pick_best_krc_candidate(
    candidates: Vec<KugouCandidate>,
    title: &str,
    artist: &str,
    duration_sec: i64,
    require_title_match: bool,
) -> Option<KugouCandidate> {
    let mut best: Option<KugouCandidate> = None;
    let mut best_score = f64::NEG_INFINITY;

    for cand in candidates {
        if cand.id.is_empty() || cand.accesskey.is_empty() {
            continue;
        }
        let cand_dur_sec = cand
            .duration
            .filter(|&d| d > 0)
            .map(|d| (d as f64 / 1000.0).round() as i64)
            .unwrap_or(0);
        let mut dur_diff = 0.0;
        if duration_sec > 0 && cand_dur_sec > 0 {
            dur_diff = (cand_dur_sec - duration_sec).abs() as f64;
            if dur_diff > MAX_DURATION_DIFF_SEC {
                continue;
            }
        }
        let title_sim = if !title.is_empty() {
            similarity(cand.song.as_deref().unwrap_or(""), title)
        } else {
            1.0
        };
        if require_title_match && !title.is_empty() && title_sim < 0.45 {
            continue;
        }
        let artist_sim = if !artist.is_empty() {
            similarity(cand.singer.as_deref().unwrap_or(""), artist)
        } else {
            0.5
        };
        let score = title_sim * 40.0 + artist_sim * 20.0 + cand.score.unwrap_or(0.0) * 0.1 - dur_diff * 1.5;
        if score > best_score {
            best_score = score;
            best = Some(cand);
        }
    }

    best
}

pub async fn fetch_kugou_word_synced_lyrics(
    client: &reqwest::Client,
    title: &str,
    artist: &str,
    duration_sec: i64,
) -> Option<LrcLibRecord> {
    if title.is_empty() {
        return None;
    }

    let duration_ms = if duration_sec > 0 {
        duration_sec * 1000
    } else {
        0
    };

    let matched_song_info = search_kugou_song_hash(client, title, artist, duration_sec).await;
    let mut chosen_candidate: Option<KugouCandidate> = None;

    if let Some(ref info) = matched_song_info {
        if let Some(ref hash) = info.hash {
            let mut params = vec![
                ("ver", "1".to_string()),
                ("man", "yes".to_string()),
                ("client", "mobi".to_string()),
                ("hash", hash.clone()),
            ];
            if duration_ms > 0 {
                params.push(("duration", duration_ms.to_string()));
            }
            if let Ok(res) = client
                .get(KUGOU_KRC_SEARCH_URL)
                .timeout(Duration::from_secs(6))
                .header("User-Agent", USER_AGENT)
                .query(&params)
                .send()
                .await
            {
                if res.status().is_success() {
                    if let Ok(parsed) = res.json::<KugouKrcSearchResponse>().await {
                        chosen_candidate =
                            pick_best_krc_candidate(parsed.candidates, title, artist, duration_sec, false);
                    }
                }
            }
        }
    }

    if chosen_candidate.is_none() {
        let keyword = if artist.is_empty() {
            title.to_string()
        } else {
            format!("{artist} - {title}")
        };
        let mut params = vec![
            ("ver", "1".to_string()),
            ("man", "yes".to_string()),
            ("client", "mobi".to_string()),
            ("keyword", keyword),
        ];
        if duration_ms > 0 {
            params.push(("duration", duration_ms.to_string()));
        }
        if let Ok(res) = client
            .get(KUGOU_KRC_SEARCH_URL)
            .timeout(Duration::from_secs(6))
            .header("User-Agent", USER_AGENT)
            .query(&params)
            .send()
            .await
        {
            if res.status().is_success() {
                if let Ok(parsed) = res.json::<KugouKrcSearchResponse>().await {
                    chosen_candidate =
                        pick_best_krc_candidate(parsed.candidates, title, artist, duration_sec, true);
                }
            }
        }
    }

    let cand = chosen_candidate?;
    let dl_res = client
        .get(KUGOU_KRC_DOWNLOAD_URL)
        .timeout(Duration::from_secs(6))
        .header("User-Agent", USER_AGENT)
        .query(&[
            ("ver", "1"),
            ("client", "pc"),
            ("id", cand.id.as_str()),
            ("accesskey", cand.accesskey.as_str()),
            ("fmt", "krc"),
            ("charset", "utf8"),
        ])
        .send()
        .await
        .ok()?;

    if !dl_res.status().is_success() {
        return None;
    }
    let dl_data: KugouKrcDownloadResponse = dl_res.json().await.ok()?;
    let decoded = decode_krc_base64(dl_data.content.as_deref()?)?;
    let enhanced_lrc = convert_krc_to_enhanced_lrc(&decoded, Some(title))?;
    let plain_lyrics = strip_tags_re().replace_all(&enhanced_lrc, "").trim().to_string();

    let safe_id = cand
        .id
        .parse::<i64>()
        .map(|n| -(2_000_000_000 + (n.abs() % 900_000_000)))
        .unwrap_or(-2_000_000_001);

    let cand_dur_sec = cand
        .duration
        .filter(|&d| d > 0)
        .map(|d| (d as f64 / 1000.0).round())
        .unwrap_or(duration_sec as f64);

    Some(LrcLibRecord {
        id: safe_id,
        track_name: matched_song_info
            .as_ref()
            .and_then(|m| m.songname.clone())
            .or(cand.song)
            .unwrap_or_else(|| title.to_string()),
        artist_name: matched_song_info
            .as_ref()
            .and_then(|m| m.singername.clone())
            .or(cand.singer)
            .unwrap_or_else(|| artist.to_string()),
        album_name: matched_song_info
            .and_then(|m| m.album_name)
            .unwrap_or_default(),
        duration: cand_dur_sec,
        instrumental: false,
        plain_lyrics: Some(plain_lyrics),
        synced_lyrics: Some(enhanced_lrc),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn decodes_and_converts_krc() {
        let sample = "[1000,1500]<0,500,0>Halo <500,500,0>dunia\n\
                      [3000,1500]<0,500,0>Baris <500,500,0>dua\n\
                      [5000,1500]<0,500,0>Baris <500,500,0>tiga";
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(sample.as_bytes()).unwrap();
        let compressed = encoder.finish().unwrap();
        let mut payload = b"krc1".to_vec();
        for (i, b) in compressed.iter().enumerate() {
            payload.push(b ^ KRC_KEY[i & 15]);
        }
        let b64 = base64::engine::general_purpose::STANDARD.encode(payload);
        let decoded = decode_krc_base64(&b64).expect("decode krc");
        let lrc = convert_krc_to_enhanced_lrc(&decoded, Some("Test")).expect("convert krc");
        assert!(lrc.contains("[00:01.000]<00:01.000>Halo <00:01.500>dunia<00:02.000>"));
    }
}
