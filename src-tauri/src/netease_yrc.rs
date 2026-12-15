use crate::lyrics_matcher::{similarity, MAX_DURATION_DIFF_SEC};
use crate::types::LrcLibRecord;
use regex::Regex;
use serde::Deserialize;
use std::sync::OnceLock;
use std::time::Duration;

const NETEASE_SEARCH_URL: &str = "https://music.163.com/api/cloudsearch/pc";
const NETEASE_LYRIC_URL: &str = "https://music.163.com/api/song/lyric";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

#[derive(Debug, Deserialize)]
struct NetEaseArtist {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NetEaseAlbum {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NetEaseSong {
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    dt: Option<i64>,
    #[serde(default)]
    ar: Vec<NetEaseArtist>,
    #[serde(default)]
    al: Option<NetEaseAlbum>,
}

#[derive(Debug, Deserialize)]
struct NetEaseSearchResult {
    #[serde(default)]
    songs: Vec<NetEaseSong>,
}

#[derive(Debug, Deserialize)]
struct NetEaseSearchResponse {
    #[serde(default)]
    result: Option<NetEaseSearchResult>,
}

#[derive(Debug, Deserialize)]
struct NetEaseYrc {
    #[serde(default)]
    lyric: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NetEaseLyricResponse {
    #[serde(default)]
    yrc: Option<NetEaseYrc>,
}

struct YrcWordToken {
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

fn yrc_line_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\[(\d+),(\d+)\](.*)$").unwrap())
}

fn yrc_word_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\((\d+),(\d+),\d+\)([^(]*)").unwrap())
}

fn credit_line_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:作词|作曲|编曲|制作人|混音|母带|录音|和声|吉他|贝斯|鼓|弦乐|监制|出品|发行|统筹|企划|词|曲)\s*[:：]").unwrap()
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

pub fn convert_yrc_to_enhanced_lrc(yrc: &str) -> Option<String> {
    if yrc.trim().is_empty() {
        return None;
    }

    let mut enhanced_lines = Vec::new();

    for raw_line in yrc.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('{') {
            continue;
        }

        let Some(caps) = yrc_line_re().captures(trimmed) else {
            continue;
        };

        let Ok(line_start_ms) = caps[1].parse::<i64>() else {
            continue;
        };
        let body = &caps[3];
        if body.is_empty() {
            continue;
        }

        let mut raw_tokens = Vec::new();
        for wm in yrc_word_re().captures_iter(body) {
            let Ok(start_ms) = wm[1].parse::<i64>() else {
                continue;
            };
            let dur_ms = wm[2].parse::<i64>().unwrap_or(300).max(80);
            let raw_text = &wm[3];
            let clean_word = raw_text.trim();
            if clean_word.is_empty() {
                continue;
            }
            let had_trailing = raw_text.chars().last().map(|c| c.is_whitespace()).unwrap_or(false);
            raw_tokens.push(YrcWordToken {
                start_ms,
                end_ms: start_ms + dur_ms,
                text: clean_word.to_string(),
                had_trailing_space: had_trailing,
            });
        }

        if raw_tokens.is_empty() {
            continue;
        }

        let plain_line: String = raw_tokens.iter().map(|t| t.text.as_str()).collect();
        if plain_line.trim().is_empty() || credit_line_re().is_match(plain_line.trim()) {
            continue;
        }

        let mut merged: Vec<YrcWordToken> = Vec::new();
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
            merged.push(YrcWordToken {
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

pub async fn fetch_netease_word_synced_lyrics(
    client: &reqwest::Client,
    title: &str,
    artist: &str,
    duration_sec: i64,
) -> Option<LrcLibRecord> {
    let query = format!("{title} {artist}").trim().to_string();
    if query.is_empty() {
        return None;
    }

    let search_res = client
        .post(NETEASE_SEARCH_URL)
        .timeout(Duration::from_secs(6))
        .header("User-Agent", USER_AGENT)
        .header("Referer", "https://music.163.com/")
        .form(&[("s", query.as_str()), ("type", "1"), ("limit", "5")])
        .send()
        .await
        .ok()?;

    if !search_res.status().is_success() {
        return None;
    }

    let search_data: NetEaseSearchResponse = search_res.json().await.ok()?;
    let songs = search_data.result?.songs;
    if songs.is_empty() {
        return None;
    }

    let mut best_song: Option<NetEaseSong> = None;
    let mut best_score = f64::NEG_INFINITY;

    for song in songs {
        let song_dur_sec = song
            .dt
            .filter(|&d| d > 0)
            .map(|d| (d as f64 / 1000.0).round() as i64)
            .unwrap_or(0);
        let mut dur_diff = 0.0;
        if duration_sec > 0 && song_dur_sec > 0 {
            dur_diff = (song_dur_sec - duration_sec).abs() as f64;
            if dur_diff > MAX_DURATION_DIFF_SEC {
                continue;
            }
        }

        let title_sim = if !title.is_empty() {
            similarity(&song.name, title)
        } else {
            1.0
        };
        if !title.is_empty() && title_sim < 0.45 {
            continue;
        }

        let artist_names: String = song
            .ar
            .iter()
            .filter_map(|a| a.name.as_deref())
            .collect::<Vec<_>>()
            .join(" ");
        let artist_sim = if !artist.is_empty() {
            similarity(&artist_names, artist)
        } else {
            0.5
        };
        if !artist.is_empty() && artist_sim < 0.35 {
            continue;
        }

        let score = title_sim * 40.0 + artist_sim * 30.0 - dur_diff * 1.5;
        if score > best_score {
            best_score = score;
            best_song = Some(song);
        }
    }

    let best = best_song?;
    let lyric_res = client
        .get(NETEASE_LYRIC_URL)
        .timeout(Duration::from_secs(6))
        .header("User-Agent", USER_AGENT)
        .header("Referer", "https://music.163.com/")
        .query(&[("id", best.id.to_string()), ("lv", "1".to_string()), ("yv", "1".to_string())])
        .send()
        .await
        .ok()?;

    if !lyric_res.status().is_success() {
        return None;
    }

    let lyric_data: NetEaseLyricResponse = lyric_res.json().await.ok()?;
    let raw_yrc = lyric_data.yrc?.lyric?;
    let enhanced_lrc = convert_yrc_to_enhanced_lrc(&raw_yrc)?;
    let plain_lyrics = strip_tags_re().replace_all(&enhanced_lrc, "").trim().to_string();

    let song_dur_sec = best
        .dt
        .filter(|&d| d > 0)
        .map(|d| (d as f64 / 1000.0).round())
        .unwrap_or(duration_sec as f64);

    let artist_joined = best
        .ar
        .iter()
        .filter_map(|a| a.name.as_deref())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ");

    Some(LrcLibRecord {
        id: -best.id.abs(),
        track_name: if best.name.is_empty() {
            title.to_string()
        } else {
            best.name
        },
        artist_name: if artist_joined.is_empty() {
            artist.to_string()
        } else {
            artist_joined
        },
        album_name: best.al.and_then(|a| a.name).unwrap_or_default(),
        duration: song_dur_sec,
        instrumental: false,
        plain_lyrics: Some(plain_lyrics),
        synced_lyrics: Some(enhanced_lrc),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_yrc_to_enhanced_lrc() {
        let yrc = "[1000,2000](1000,500,0)Hello (1500,500,0)world\n\
                   [3000,2000](3000,500,0)Line (3500,500,0)two\n\
                   [5000,2000](5000,500,0)Line (5500,500,0)three";
        let out = convert_yrc_to_enhanced_lrc(yrc).expect("should convert");
        assert!(out.contains("[00:01.000]<00:01.000>Hello <00:01.500>world<00:02.000>"));
    }
}
