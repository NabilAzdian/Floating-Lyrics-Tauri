import type { LyricLine, LyricWord } from '../types/smtc';

const TIMESTAMP_TAG_RE = /\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]/g;
const ENHANCED_TAG_RE = /<(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?>/g;
const METADATA_TAG_RE = /^\[[a-zA-Z]+:[^\]]*\]$/;

function parseTimestampMatch(minStr: string, secStr: string, fracRaw = '0'): number | null {
  const minutes = Number.parseInt(minStr, 10);
  const seconds = Number.parseInt(secStr, 10);
  let msPart = 0;

  if (fracRaw.length === 1) {
    msPart = Number.parseInt(fracRaw, 10) * 100;
  } else if (fracRaw.length === 2) {
    msPart = Number.parseInt(fracRaw, 10) * 10;
  } else {
    msPart = Number.parseInt(fracRaw.slice(0, 3), 10);
  }

  if (Number.isNaN(minutes) || Number.isNaN(seconds) || Number.isNaN(msPart)) {
    return null;
  }

  return minutes * 60_000 + seconds * 1000 + msPart;
}

function parseEnhancedWords(rawText: string, lineStartMs: number): { cleanText: string; words?: LyricWord[] } {
  ENHANCED_TAG_RE.lastIndex = 0;
  const tagMatches = [...rawText.matchAll(ENHANCED_TAG_RE)];
  if (tagMatches.length === 0) {
    return { cleanText: rawText.trim() };
  }

  const rawWords: { text: string; startMs: number }[] = [];
  let cursor = 0;

  // Text before the first <mm:ss.xx> tag belongs to lineStartMs
  const firstIdx = tagMatches[0].index ?? 0;
  const leading = rawText.slice(0, firstIdx).trim();
  if (leading) {
    for (const part of leading.split(/\s+/)) {
      if (part) rawWords.push({ text: part, startMs: lineStartMs });
    }
  }

  let trailingEndMs: number | null = null;

  for (let i = 0; i < tagMatches.length; i++) {
    const m = tagMatches[i];
    const startIdx = m.index ?? 0;
    cursor = startIdx + m[0].length;
    const nextIdx = i + 1 < tagMatches.length ? (tagMatches[i + 1].index ?? rawText.length) : rawText.length;
    const segText = rawText.slice(cursor, nextIdx).trim();
    const tagMs = parseTimestampMatch(m[1], m[2], m[3]) ?? lineStartMs;

    if (segText) {
      const parts = segText.split(/\s+/).filter(Boolean);
      for (const part of parts) {
        rawWords.push({ text: part, startMs: tagMs });
      }
      trailingEndMs = null;
    } else if (i === tagMatches.length - 1 && rawWords.length > 0) {
      trailingEndMs = tagMs;
    }
  }

  if (rawWords.length === 0) {
    return { cleanText: rawText.replace(ENHANCED_TAG_RE, '').trim() };
  }

  const words: LyricWord[] = rawWords.map((w, idx) => {
    const nextStart =
      idx + 1 < rawWords.length
        ? rawWords[idx + 1].startMs
        : trailingEndMs !== null
          ? trailingEndMs
          : w.startMs + 600;
    const endMs = Math.max(w.startMs + 140, nextStart);
    return {
      text: w.text,
      startMs: w.startMs,
      endMs,
    };
  });

  const cleanText = words.map((w) => w.text).join(' ').trim();
  return { cleanText, words };
}

export function parseLrc(lrcContent: string): LyricLine[] {
  if (!lrcContent) return [];

  const lines = lrcContent.split(/\r?\n/);
  const parsed: LyricLine[] = [];

  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (!trimmed) continue;

    TIMESTAMP_TAG_RE.lastIndex = 0;
    const matches = [...trimmed.matchAll(TIMESTAMP_TAG_RE)];

    if (matches.length === 0) {
      if (METADATA_TAG_RE.test(trimmed)) {
        continue;
      }
      continue;
    }

    const rawBody = trimmed.replace(TIMESTAMP_TAG_RE, '').trim();

    for (const match of matches) {
      const timeMs = parseTimestampMatch(match[1], match[2], match[3]);
      if (timeMs === null) continue;

      const { cleanText, words } = parseEnhancedWords(rawBody, timeMs);
      parsed.push({
        timeMs,
        text: cleanText,
        ...(words ? { words } : {}),
      });
    }
  }

  parsed.sort((a, b) => a.timeMs - b.timeMs);
  return parsed;
}

export function findActiveLyricIndex(lines: LyricLine[], currentTimeMs: number): number {
  if (lines.length === 0) return -1;
  if (currentTimeMs < lines[0].timeMs) return -1;

  let low = 0;
  let high = lines.length - 1;
  let result = 0;

  while (low <= high) {
    const mid = (low + high) >> 1;
    if (lines[mid].timeMs <= currentTimeMs) {
      result = mid;
      low = mid + 1;
    } else {
      high = mid - 1;
    }
  }

  return result;
}

export function buildLineWords(
  text: string,
  lineStartMs: number,
  nextLineStartMs: number | null,
  existingWords?: LyricWord[],
  preSplitWords?: string[]
): LyricWord[] {
  if (existingWords && existingWords.length > 0 && !preSplitWords) {
    return existingWords.map((w, idx) => {
      const fallbackEnd =
        idx + 1 < existingWords.length
          ? Math.max(w.startMs + 120, existingWords[idx + 1].startMs)
          : nextLineStartMs !== null
            ? Math.max(w.startMs + 200, Math.min(nextLineStartMs, w.startMs + 1800))
            : w.endMs;
      return {
        text: w.text,
        startMs: w.startMs,
        endMs: Math.max(w.startMs + 120, Math.min(w.endMs, fallbackEnd)),
      };
    });
  }

  const tokens =
    preSplitWords && preSplitWords.length > 0
      ? preSplitWords.filter(Boolean)
      : text.trim().split(/\s+/).filter(Boolean);

  if (tokens.length === 0) return [];

  // If real per-word/char timestamps exist alongside preSplitWords (e.g. Japanese KRC -> Kana/Romaji),
  // anchor the span to the real vocal start & end timestamps instead of guessing breath pauses.
  const hasAnchoredBounds = Boolean(existingWords && existingWords.length > 0);
  const anchoredStartMs = hasAnchoredBounds ? existingWords![0].startMs : lineStartMs;
  const anchoredEndMs = hasAnchoredBounds
    ? existingWords![existingWords!.length - 1].endMs
    : null;

  const totalChars = tokens.reduce((acc, w) => acc + w.length, 0);
  const rawSpan = nextLineStartMs !== null ? Math.max(400, nextLineStartMs - anchoredStartMs) : null;
  const maxEstimatedSpan = Math.min(9500, Math.max(2400, totalChars * 250));
  const effectiveDuration =
    anchoredEndMs !== null
      ? Math.max(300, anchoredEndMs - anchoredStartMs)
      : rawSpan !== null
        ? Math.min(rawSpan * 0.88, maxEstimatedSpan)
        : Math.min(9000, Math.max(2200, totalChars * 220));

  const weights = tokens.map((w) => {
    const punctBoost = /[,.!?。、！？]$/.test(w) ? 1.5 : 0;
    return Math.max(1, w.length) + punctBoost;
  });
  const totalWeight = weights.reduce((a, b) => a + b, 0) || 1;

  const result: LyricWord[] = [];
  let cursorMs = anchoredStartMs;

  for (let i = 0; i < tokens.length; i++) {
    const durMs = (weights[i] / totalWeight) * effectiveDuration;
    const startMs = cursorMs;
    const endMs = i === tokens.length - 1 ? anchoredStartMs + effectiveDuration : cursorMs + durMs;
    result.push({
      text: tokens[i],
      startMs,
      endMs: Math.max(startMs + 80, endMs),
    });
    cursorMs = endMs;
  }

  return result;
}
