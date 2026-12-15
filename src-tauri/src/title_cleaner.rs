use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CleanedTrackMetadata {
    pub track_key: String,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_sec: i64,
    pub fallback_artist: String,
    pub fallback_title: String,
    pub search_query: String,
    pub fallback_search_query: String,
}

fn normalize_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn bracketed_noise_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\s*[\(\[【（][^\)\]】）]*\b(?:official\s*(?:music\s*)?(?:video|mv|m/v|audio|lyric\s*video|lyrics|visualizer)|lyric\s*video|lyrics?\s*video|lyrics|audio\s*only|official|hd|4k|8k|hq|sub\s*indo|indo\s*sub|color\s*coded|remaster(?:ed)?(?:\s*\d{4})?|full\s*ver(?:sion)?|mv|m/v)\b[^\)\]】）]*[\)\]】）]").unwrap()
    })
}

fn trailing_noise_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\s*(?:[-–—|•/]+|\b)\s*(?:official\s*(?:music\s*)?(?:video|mv|m/v|audio|lyric\s*video|visualizer)|lyric\s*video|lyrics\s*video|lyrics|audio\s*only|sub\s*indo|color\s*coded|remaster(?:ed)?(?:\s*\d{4})?|hd|4k)\s*$").unwrap()
    })
}

fn feat_bracket_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\s*[\(\[【（]\s*(?:feat\.?|ft\.?|featuring)\s+[^\)\]】）]+[\)\]】）]").unwrap()
    })
}

fn feat_inline_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\s+(?:feat\.?|ft\.?|featuring)\s+.+$").unwrap())
}

fn topic_suffix_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\s*[-–—]\s*Topic\s*$").unwrap())
}

fn official_channel_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\s+(?:Official\s*(?:YouTube\s*)?Channel|VEVO)\s*$").unwrap())
}

fn separator_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+(?:-|–|—)\s+").unwrap())
}

fn browser_app_id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[\\!._-])(?:chrome|chromium|msedge|microsoftedge|firefox|brave|opera|vivaldi|zen|waterfox|floorp|arc)(?:\.exe)?(?:$|[!._-])|thebrowsercompany\.arc").unwrap()
    })
}

fn strip_video_noise(value: &str) -> String {
    let mut result = value.to_string();
    loop {
        let prev = result.clone();
        let r1 = bracketed_noise_re().replace_all(&result, " ").into_owned();
        let r2 = trailing_noise_re().replace_all(&r1, " ").into_owned();
        result = normalize_whitespace(&r2);
        if result == prev {
            break;
        }
    }
    result
}

fn strip_feat(value: &str) -> String {
    let r1 = feat_bracket_re().replace_all(value, " ");
    let r2 = feat_inline_re().replace_all(&r1, " ");
    normalize_whitespace(&r2)
}

fn clean_artist_name(raw_artist: &str) -> String {
    let r1 = topic_suffix_re().replace_all(raw_artist, "");
    let r2 = official_channel_re().replace_all(&r1, "");
    normalize_whitespace(&r2)
}

pub fn clean_track_metadata(
    title: &str,
    artist: &str,
    album: &str,
    source_app_id: &str,
    duration_ms: i64,
) -> CleanedTrackMetadata {
    let raw_title = normalize_whitespace(title);
    let raw_artist = clean_artist_name(artist);
    let clean_album = strip_video_noise(album);
    let duration_sec = if duration_ms > 0 {
        (duration_ms as f64 / 1000.0).round() as i64
    } else {
        0
    };

    let mut cleaned_title = strip_video_noise(&raw_title);
    let mut cleaned_artist = raw_artist;

    if let Some(m) = separator_re().find(&cleaned_title) {
        let left = normalize_whitespace(&cleaned_title[..m.start()]);
        let right = normalize_whitespace(&cleaned_title[m.end()..]);
        let artist_lower = cleaned_artist.to_lowercase();
        let should_split = !left.is_empty()
            && !right.is_empty()
            && (browser_app_id_re().is_match(source_app_id)
                || cleaned_artist.is_empty()
                || artist_lower == "youtube"
                || artist_lower == "unknown");

        if should_split {
            cleaned_artist = clean_artist_name(&left);
            cleaned_title = right;
        }
    }

    let fallback_artist = strip_feat(&cleaned_artist);
    let fallback_title = strip_feat(&cleaned_title);

    let search_query = normalize_whitespace(&format!("{cleaned_artist} {cleaned_title}"));
    let fallback_search_query = normalize_whitespace(&format!("{fallback_artist} {fallback_title}"));

    let key_artist = if fallback_artist.is_empty() {
        cleaned_artist.to_lowercase()
    } else {
        fallback_artist.to_lowercase()
    };
    let key_title = if fallback_title.is_empty() {
        cleaned_title.to_lowercase()
    } else {
        fallback_title.to_lowercase()
    };

    let final_title = if cleaned_title.is_empty() {
        raw_title
    } else {
        cleaned_title
    };
    let final_fallback_title = if fallback_title.is_empty() {
        final_title.clone()
    } else {
        fallback_title
    };

    CleanedTrackMetadata {
        track_key: format!("{key_artist}::{key_title}"),
        artist: cleaned_artist,
        title: final_title,
        album: clean_album,
        duration_sec,
        fallback_artist,
        fallback_title: final_fallback_title,
        search_query: search_query.clone(),
        fallback_search_query: if fallback_search_query.is_empty() {
            search_query
        } else {
            fallback_search_query
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_youtube_topic_and_mv_noise() {
        let meta = clean_track_metadata(
            "Yorushika - Harudorobou (Official Music Video) [HD]",
            "Yorushika - Topic",
            "",
            "chrome.exe",
            245_000,
        );
        assert_eq!(meta.artist, "Yorushika");
        assert_eq!(meta.title, "Harudorobou");
        assert_eq!(meta.duration_sec, 245);
        assert_eq!(meta.track_key, "yorushika::harudorobou");
    }
}
