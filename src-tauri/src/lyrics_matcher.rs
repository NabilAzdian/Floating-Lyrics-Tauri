use crate::types::LrcLibRecord;
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

pub const MAX_DURATION_DIFF_SEC: f64 = 10.0;

fn bracket_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[\(\[\{\u{3010}\u{ff08}].*?[\)\]\}\u{3011}\u{ff09}]").unwrap())
}

fn feat_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\b(?:feat|ft|featuring)\b\.?.*$").unwrap())
}

fn non_alnum_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^\p{L}\p{N}]+").unwrap())
}

fn word_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?>").unwrap())
}

pub fn normalize_for_match(value: &str) -> String {
    let nfkc: String = value.nfkc().collect();
    let lower = nfkc.to_lowercase();
    let no_brackets = bracket_re().replace_all(&lower, " ");
    let no_feat = feat_re().replace_all(&no_brackets, " ");
    let alnum = non_alnum_re().replace_all(&no_feat, " ");
    alnum.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn bigrams(value: &str) -> Vec<String> {
    let compact: Vec<char> = value.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return Vec::new();
    }
    if compact.len() < 2 {
        return vec![compact.into_iter().collect()];
    }
    compact.windows(2).map(|w| w.iter().collect()).collect()
}

pub fn similarity(a: &str, b: &str) -> f64 {
    let na = normalize_for_match(a);
    let nb = normalize_for_match(b);
    if na.is_empty() || nb.is_empty() {
        return 0.0;
    }
    if na == nb {
        return 1.0;
    }
    if na.contains(&nb) || nb.contains(&na) {
        return 0.9;
    }

    let ga = bigrams(&na);
    let gb = bigrams(&nb);
    if ga.is_empty() || gb.is_empty() {
        return 0.0;
    }

    let mut counts: HashMap<&str, usize> = HashMap::new();
    for g in &ga {
        *counts.entry(g.as_str()).or_insert(0) += 1;
    }
    let mut overlap = 0usize;
    for g in &gb {
        if let Some(c) = counts.get_mut(g.as_str()) {
            if *c > 0 {
                overlap += 1;
                *c -= 1;
            }
        }
    }
    (2.0 * overlap as f64) / ((ga.len() + gb.len()) as f64)
}

pub fn has_word_timing(record: Option<&LrcLibRecord>) -> bool {
    record
        .and_then(|r| r.synced_lyrics.as_deref())
        .map(|s| word_tag_re().is_match(s))
        .unwrap_or(false)
}

fn content_rank(record: &LrcLibRecord) -> i32 {
    if has_word_timing(Some(record)) {
        4
    } else if record
        .synced_lyrics
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
    {
        3
    } else if record
        .plain_lyrics
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
    {
        2
    } else if record.instrumental {
        1
    } else {
        0
    }
}

pub fn pick_best_candidate(
    candidates: &[LrcLibRecord],
    title: &str,
    artist: &str,
    duration_sec: i64,
) -> Option<LrcLibRecord> {
    let mut best: Option<LrcLibRecord> = None;
    let mut best_score = f64::NEG_INFINITY;

    for candidate in candidates {
        let rank = content_rank(candidate);
        if rank == 0 {
            continue;
        }

        let mut duration_diff = 0.0;
        if duration_sec > 0 {
            if candidate.duration <= 0.0 {
                continue;
            }
            duration_diff = (candidate.duration - duration_sec as f64).abs();
            if duration_diff > MAX_DURATION_DIFF_SEC {
                continue;
            }
        }

        let title_sim = if !title.is_empty() {
            similarity(&candidate.track_name, title)
        } else {
            1.0
        };
        if !title.is_empty() && title_sim < 0.35 {
            continue;
        }

        let artist_sim = if !artist.is_empty() {
            similarity(&candidate.artist_name, artist)
        } else {
            0.5
        };

        let score = (rank as f64) * 100.0 + title_sim * 30.0 + artist_sim * 20.0 - duration_diff * 1.5;
        if score > best_score {
            best_score = score;
            best = Some(candidate.clone());
        }
    }

    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similarity_handles_exact_and_substring() {
        assert_eq!(similarity("Harudorobou", "Harudorobou (Official)"), 1.0);
        assert!(similarity("The Cut That Always Bleeds", "Cut That Always Bleeds") >= 0.9);
    }
}
