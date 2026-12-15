import { CSSProperties, useEffect, useMemo, useRef } from 'react';
import type { AppSettings, LyricLine, LyricWord, LyricsState } from '../types/smtc';
import { buildLineWords } from '../utils/lrc-parser';
import { buildTextShadow, toRgba } from '../utils/settings-defaults';

interface LyricsViewProps {
  lyrics: LyricsState;
  parsedLines: LyricLine[];
  activeIndex: number;
  subscribeTick: (cb: (effectivePosMs: number) => void) => () => void;
  settings: AppSettings;
  canSeek: boolean;
  editMode: boolean;
  hardLocked: boolean;
  onSeek: (timeMs: number) => void;
  onOpenSearch: () => void;
}

function buildCrispReadabilityFilter(intensity: number): string {
  const parts: string[] = [];
  const k = Math.min(1, Math.max(0, intensity / 100));
  if (k > 0) {
    parts.push(`drop-shadow(0 1px 2px rgba(0, 0, 0, ${(0.92 * k).toFixed(2)}))`);
    parts.push(`drop-shadow(0 2px 5px rgba(0, 0, 0, ${(0.72 * k).toFixed(2)}))`);
  }
  return parts.length > 0 ? parts.join(' ') : 'none';
}

function updateWordSpanElements(
  spans: (HTMLSpanElement | null)[],
  words: LyricWord[],
  effectivePosMs: number
): void {
  const len = Math.min(spans.length, words.length);
  for (let i = 0; i < len; i++) {
    const el = spans[i];
    if (!el) continue;
    const w = words[i];

    if (effectivePosMs >= w.endMs) {
      if (el.dataset.wordState !== 'past') {
        el.dataset.wordState = 'past';
        el.style.setProperty('--word-p', '100%');
      }
    } else if (effectivePosMs < w.startMs) {
      if (el.dataset.wordState !== 'upcoming') {
        el.dataset.wordState = 'upcoming';
        el.style.setProperty('--word-p', '0%');
      }
    } else {
      const span = Math.max(1, w.endMs - w.startMs);
      const pct = Math.min(100, Math.max(0, ((effectivePosMs - w.startMs) / span) * 100));
      if (el.dataset.wordState !== 'active') {
        el.dataset.wordState = 'active';
      }
      el.style.setProperty('--word-p', `${pct.toFixed(1)}%`);
    }
  }
}

export function LyricsView({
  lyrics,
  parsedLines,
  activeIndex,
  subscribeTick,
  settings,
  canSeek,
  editMode,
  hardLocked,
  onSeek,
  onOpenSearch,
}: LyricsViewProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const activeLineRef = useRef<HTMLButtonElement | null>(null);
  const prevTrackKeyRef = useRef<string>(lyrics.trackKey);

  const mainWordSpansRef = useRef<(HTMLSpanElement | null)[]>([]);
  const romajiWordSpansRef = useRef<(HTMLSpanElement | null)[]>([]);

  const { typography, appearance, general, language } = settings;
  const isDualJapanese = lyrics.isJapanese && language.autoRomaji;

  useEffect(() => {
    const trackChanged = prevTrackKeyRef.current !== lyrics.trackKey;
    prevTrackKeyRef.current = lyrics.trackKey;

    if (lyrics.status !== 'synced' || typography.visibleLines === 1) return;
    const behavior: ScrollBehavior =
      trackChanged || general.lyricTransition === 'none' ? 'auto' : 'smooth';

    if (activeLineRef.current) {
      activeLineRef.current.scrollIntoView({
        behavior,
        block: 'center',
      });
    } else if (containerRef.current && activeIndex === -1) {
      containerRef.current.scrollTo({
        top: 0,
        behavior,
      });
    }
  }, [activeIndex, lyrics.status, lyrics.trackKey, typography.visibleLines, general.lyricTransition]);

  const activeLine = activeIndex >= 0 ? parsedLines[activeIndex] : null;
  const nextLine =
    activeIndex >= 0 && activeIndex + 1 < parsedLines.length ? parsedLines[activeIndex + 1] : null;
  const activeJp = activeIndex >= 0 ? lyrics.japaneseLines[activeIndex] : undefined;

  const hasRealWordTiming = Boolean(activeLine?.words && activeLine.words.length > 0);
  const shouldUseWordKaraoke =
    general.karaokeMode === 'auto' ||
    (general.karaokeMode === 'real' && hasRealWordTiming);

  const romajiOnlyMode = isDualJapanese && language.japaneseTopLine === 'none';

  const activeMainWords = useMemo(() => {
    if (!shouldUseWordKaraoke || !activeLine) return [];
    if (romajiOnlyMode && activeJp) {
      return buildLineWords(
        activeJp.romaji,
        activeLine.timeMs,
        nextLine ? nextLine.timeMs : null,
        activeLine.words,
        activeJp.romajiWords
      );
    }
    const useKana = isDualJapanese && language.japaneseTopLine === 'kana' && activeJp;
    const displayText = useKana ? activeJp.kana : activeLine.text;
    const preSplit = useKana ? activeJp.kanaWords : undefined;
    return buildLineWords(
      displayText,
      activeLine.timeMs,
      nextLine ? nextLine.timeMs : null,
      activeLine.words,
      preSplit
    );
  }, [
    shouldUseWordKaraoke,
    activeLine,
    nextLine,
    isDualJapanese,
    romajiOnlyMode,
    language.japaneseTopLine,
    activeJp,
  ]);

  const activeRomajiWords = useMemo(() => {
    if (
      !shouldUseWordKaraoke ||
      !activeLine ||
      !isDualJapanese ||
      romajiOnlyMode ||
      !activeJp
    ) {
      return [];
    }
    return buildLineWords(
      activeJp.romaji,
      activeLine.timeMs,
      nextLine ? nextLine.timeMs : null,
      activeLine.words,
      activeJp.romajiWords
    );
  }, [
    shouldUseWordKaraoke,
    activeLine,
    nextLine,
    isDualJapanese,
    romajiOnlyMode,
    activeJp,
  ]);

  // Animate word-by-word karaoke directly on DOM refs without React re-renders
  useEffect(() => {
    mainWordSpansRef.current.length = activeMainWords.length;
    romajiWordSpansRef.current.length = activeRomajiWords.length;

    if (!shouldUseWordKaraoke || lyrics.status !== 'synced' || activeIndex < 0) {
      return;
    }

    return subscribeTick((effectivePosMs) => {
      updateWordSpanElements(mainWordSpansRef.current, activeMainWords, effectivePosMs);
      if (activeRomajiWords.length > 0) {
        updateWordSpanElements(romajiWordSpansRef.current, activeRomajiWords, effectivePosMs);
      }
    });
  }, [
    subscribeTick,
    shouldUseWordKaraoke,
    lyrics.status,
    activeIndex,
    activeMainWords,
    activeRomajiWords,
  ]);

  const baseFontStyle: CSSProperties = {
    fontFamily: typography.fontFamily,
    fontWeight: Number(typography.fontWeight),
    lineHeight: typography.lineHeight,
    letterSpacing: `${typography.letterSpacing}px`,
    textAlign: typography.textAlign,
  };

  const justifyClass =
    typography.textAlign === 'left'
      ? 'justify-start'
      : typography.textAlign === 'right'
        ? 'justify-end'
        : 'justify-center';

  const alignItemsClass =
    typography.textAlign === 'left'
      ? 'items-start text-left'
      : typography.textAlign === 'right'
        ? 'items-end text-right'
        : 'items-center text-center';

  const passiveShadow = buildTextShadow(appearance.textShadowIntensity);
  const activeShadow = buildTextShadow(
    appearance.textShadowIntensity,
    appearance.activeTextColor,
    appearance.activeGlowEnabled
  );
  const karaokeFilter = buildCrispReadabilityFilter(appearance.textShadowIntensity);

  const strokeStyle: CSSProperties = appearance.textStrokeEnabled
    ? {
        WebkitTextStroke: `${appearance.textStrokeWidth}px rgba(0, 0, 0, 0.85)`,
        paintOrder: 'stroke fill',
      }
    : {};

  const transitionClass =
    general.lyricTransition === 'none'
      ? 'transition-none'
      : general.lyricTransition === 'fade'
        ? 'transition-[opacity,color,text-shadow] duration-300 ease-out'
        : 'transition-all duration-300 ease-out';

  const wordGlow = appearance.activeGlowEnabled
    ? `drop-shadow(0 0 4px ${toRgba({ color: appearance.activeTextColor.color, alpha: 0.3 })})`
    : 'none';

  const karaokeVars = {
    '--word-active-color': toRgba(appearance.activeTextColor),
    '--word-idle-color': toRgba(appearance.upcomingTextColor),
    '--word-active-glow': wordGlow,
  } as CSSProperties;

  if (lyrics.status === 'idle') {
    return (
      <div
        style={{
          ...baseFontStyle,
          fontSize: `${typography.passiveFontSize}px`,
          color: toRgba(appearance.upcomingTextColor),
          textShadow: passiveShadow,
          ...strokeStyle,
        }}
        className="flex h-full items-center justify-center px-3 text-center"
      >
        Putar audio di Spotify, YouTube, atau player lokal untuk melihat lirik
      </div>
    );
  }

  if (lyrics.status === 'loading') {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-1.5 px-3 text-center">
        <div className="icon-shadow-sunamu h-4 w-4 animate-spin rounded-full border-2 border-white/25 border-t-white" />
        <span
          style={{
            ...baseFontStyle,
            fontSize: `${typography.passiveFontSize}px`,
            color: toRgba(appearance.upcomingTextColor),
            textShadow: passiveShadow,
          }}
        >
          Mencari lirik...
        </span>
      </div>
    );
  }

  if (lyrics.status === 'instrumental') {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-1 px-3 text-center">
        <svg
          viewBox="0 0 24 24"
          style={{ color: toRgba(appearance.activeTextColor) }}
          className="icon-shadow-sunamu h-6 w-6 fill-current"
          aria-hidden="true"
        >
          <path d="M12 3v10.55c-.59-.34-1.27-.55-2-.55-2.21 0-4 1.79-4 4s1.79 4 4 4 4-1.79 4-4V7h4V3h-6z" />
        </svg>
        <span
          style={{
            ...baseFontStyle,
            fontSize: `${typography.activeFontSize}px`,
            color: toRgba(appearance.activeTextColor),
            textShadow: activeShadow,
            ...strokeStyle,
          }}
        >
          Instrumental
        </span>
      </div>
    );
  }

  if (lyrics.status === 'not-found' || lyrics.status === 'error') {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 px-3 text-center">
        <span
          style={{
            ...baseFontStyle,
            fontSize: `${typography.passiveFontSize}px`,
            color: toRgba(appearance.upcomingTextColor),
            textShadow: passiveShadow,
            ...strokeStyle,
          }}
        >
          {lyrics.status === 'error'
            ? `Gagal memuat lirik${lyrics.errorMessage ? `: ${lyrics.errorMessage}` : ''}`
            : 'Lirik tidak ditemukan'}
        </span>
        {!hardLocked && (
          <button
            type="button"
            data-interactive="true"
            data-no-drag="true"
            onClick={onOpenSearch}
            className="rounded-full border border-white/20 bg-black/45 px-3 py-1 text-[11px] font-medium text-white shadow-md backdrop-blur-md transition hover:bg-black/65"
          >
            Cari Lirik Manual
          </button>
        )}
      </div>
    );
  }

  if (lyrics.status === 'plain' && lyrics.plainLyrics) {
    const plainLines = lyrics.plainLyrics.split(/\r?\n/);
    return (
      <div
        data-interactive={!hardLocked ? 'true' : undefined}
        data-no-drag="true"
        className="relative h-full w-full overflow-hidden"
      >
        <div className="pointer-events-none absolute top-0.5 right-1.5 z-10 flex items-center gap-1">
          {language.translateEnabled && lyrics.translationLoading && (
            <span className="text-shadow-sunamu-soft rounded bg-black/45 px-1.5 py-0.5 text-[10px] font-medium text-white/80">
              Menerjemahkan...
            </span>
          )}
          <span className="text-shadow-sunamu-soft rounded bg-black/40 px-1.5 py-0.5 text-[10px] font-medium text-amber-200">
            Plain
          </span>
        </div>
        <div
          style={{
            ...baseFontStyle,
            fontSize: `${typography.passiveFontSize}px`,
            color: toRgba(appearance.activeTextColor),
            textShadow: passiveShadow,
            ...strokeStyle,
          }}
          className="lyrics-scroll flex h-full w-full flex-col gap-1.5 overflow-y-auto px-3 py-2"
        >
          {plainLines.map((plainLine, idx) => {
            const jp = isDualJapanese ? lyrics.japaneseLines[idx] : undefined;
            const tr = language.translateEnabled ? lyrics.translations[idx] : undefined;
            const topText =
              jp && romajiOnlyMode
                ? jp.romaji
                : jp && language.japaneseTopLine === 'kana'
                  ? jp.kana
                  : plainLine;

            if (!plainLine.trim()) {
              return <div key={idx} className="h-2" />;
            }

            return (
              <div key={idx} className={`flex flex-col ${alignItemsClass}`}>
                <span>{topText}</span>
                {jp && !romajiOnlyMode && (
                  <span
                    style={{
                      fontSize: `${Math.max(10, Math.round(typography.passiveFontSize * 0.85))}px`,
                      color: toRgba(appearance.upcomingTextColor),
                    }}
                    className="font-normal opacity-90"
                  >
                    {jp.romaji}
                  </span>
                )}
                {tr && (
                  <span
                    style={{
                      fontSize: `${Math.max(10, Math.round(typography.passiveFontSize * 0.82))}px`,
                      color: toRgba(appearance.passedTextColor),
                    }}
                    className="italic opacity-90"
                  >
                    {tr}
                  </span>
                )}
              </div>
            );
          })}
        </div>
      </div>
    );
  }

  const renderLineContent = (line: LyricLine, index: number, isActive: boolean) => {
    const jp = isDualJapanese ? lyrics.japaneseLines[index] : undefined;
    const tr = language.translateEnabled ? lyrics.translations[index] : undefined;
    const topText =
      jp && romajiOnlyMode
        ? jp.romaji
        : jp && language.japaneseTopLine === 'kana'
          ? jp.kana
          : line.text;
    const fontSize = isActive ? typography.activeFontSize : typography.passiveFontSize;
    const subSize = Math.max(10, Math.round(fontSize * (isActive ? 0.78 : 0.82)));
    const trSize = Math.max(10, Math.round(fontSize * 0.74));

    if (!topText && !jp && !tr) {
      return <span>{isActive ? '• • •' : ' '}</span>;
    }

    const useKaraokeWords = isActive && shouldUseWordKaraoke && activeMainWords.length > 0;

    return (
      <span className={`flex flex-col gap-0.5 ${alignItemsClass}`}>
        {useKaraokeWords ? (
          <span
            style={{
              ...karaokeVars,
              filter: karaokeFilter,
            }}
            className={`flex flex-wrap ${!/\s/.test(topText) ? 'gap-x-0' : 'gap-x-[0.28em]'} ${justifyClass}`}
          >
            {activeMainWords.map((w, wIdx) => (
              <span
                key={`${index}-mw-${wIdx}`}
                ref={(el) => {
                  mainWordSpansRef.current[wIdx] = el;
                }}
                data-word={w.text}
                data-word-state="upcoming"
                className="karaoke-word"
              >
                {w.text}
              </span>
            ))}
          </span>
        ) : (
          <span>{topText || (isActive ? '• • •' : ' ')}</span>
        )}

        {jp && !romajiOnlyMode && (
          <span
            style={{
              fontSize: `${subSize}px`,
              lineHeight: 1.25,
              ...karaokeVars,
              filter: isActive && shouldUseWordKaraoke ? karaokeFilter : undefined,
            }}
            className={`flex flex-wrap gap-x-[0.28em] ${justifyClass} ${
              isActive ? 'opacity-95' : 'opacity-80'
            }`}
          >
            {isActive && shouldUseWordKaraoke && activeRomajiWords.length > 0 ? (
              activeRomajiWords.map((w, wIdx) => (
                <span
                  key={`${index}-rw-${wIdx}`}
                  ref={(el) => {
                    romajiWordSpansRef.current[wIdx] = el;
                  }}
                  data-word={w.text}
                  data-word-state="upcoming"
                  className="karaoke-word"
                >
                  {w.text}
                </span>
              ))
            ) : (
              <span>{jp.romaji}</span>
            )}
          </span>
        )}

        {tr && (
          <span
            style={{
              fontSize: `${trSize}px`,
              lineHeight: 1.25,
              color: isActive
                ? toRgba(appearance.upcomingTextColor)
                : toRgba(appearance.passedTextColor),
              textShadow: passiveShadow,
            }}
            className="font-normal italic opacity-85"
          >
            {tr}
          </span>
        )}
      </span>
    );
  };

  // Single-line mode (visibleLines === 1)
  if (typography.visibleLines === 1) {
    const idx = activeIndex >= 0 ? activeIndex : 0;
    const currentLine = parsedLines[idx];
    const isActiveLine = activeIndex >= 0;
    return (
      <div className={`relative flex h-full w-full flex-col justify-center px-2 ${alignItemsClass}`}>
        {language.translateEnabled && lyrics.translationLoading && (
          <span className="text-shadow-sunamu-soft pointer-events-none absolute top-0.5 right-1.5 z-10 rounded bg-black/45 px-1.5 py-0.5 text-[10px] font-medium text-white/80">
            Menerjemahkan...
          </span>
        )}
        {currentLine && (
          <div
            key={`${lyrics.trackKey}-${idx}`}
            style={{
              ...baseFontStyle,
              fontSize: `${typography.activeFontSize}px`,
              color: isActiveLine
                ? toRgba(appearance.activeTextColor)
                : toRgba(appearance.upcomingTextColor),
              textShadow:
                isActiveLine && shouldUseWordKaraoke && activeMainWords.length > 0
                  ? 'none'
                  : isActiveLine
                    ? activeShadow
                    : passiveShadow,
              ...strokeStyle,
            }}
            className={`max-w-full px-2 py-1 ${transitionClass}`}
          >
            {renderLineContent(currentLine, idx, isActiveLine)}
          </div>
        )}
      </div>
    );
  }

  const halfWindow = (typography.visibleLines - 1) / 2;
  const allowLineClick = editMode && canSeek && !hardLocked;

  return (
    <div className="relative h-full w-full">
      {language.translateEnabled && lyrics.translationLoading && (
        <span className="text-shadow-sunamu-soft pointer-events-none absolute top-0.5 right-1.5 z-10 rounded bg-black/45 px-1.5 py-0.5 text-[10px] font-medium text-white/80">
          Menerjemahkan...
        </span>
      )}
      <div
        ref={containerRef}
        className="no-scrollbar relative h-full w-full overflow-y-auto mask-[linear-gradient(to_bottom,transparent_0%,black_14%,black_86%,transparent_100%)] px-2 py-12"
      >
        <div className={`flex flex-col gap-2 ${alignItemsClass}`}>
          {parsedLines.map((line, index) => {
            const isActive = index === activeIndex;
            const isPassed = activeIndex !== -1 && index < activeIndex;
            const distance =
              activeIndex === -1 ? index : Math.abs(index - activeIndex);

            const isWithinVisibleLines =
              activeIndex === -1 ? index < typography.visibleLines : distance <= halfWindow;

            let transformCss = 'scale(1)';
            if (!isActive) {
              if (general.lyricTransition === 'scale') {
                transformCss = 'scale(0.95)';
              } else if (general.lyricTransition === 'slide') {
                transformCss = isPassed ? 'translateY(-3px)' : 'translateY(3px)';
              }
            }

            const lineColor = isActive
              ? toRgba(appearance.activeTextColor)
              : isPassed
                ? toRgba(appearance.passedTextColor)
                : toRgba(appearance.upcomingTextColor);

            const useClipKaraoke =
              isActive && shouldUseWordKaraoke && activeMainWords.length > 0;

            return (
              <button
                key={`${line.timeMs}-${index}`}
                ref={isActive ? activeLineRef : undefined}
                type="button"
                disabled={!allowLineClick}
                data-no-drag={allowLineClick ? 'true' : undefined}
                onClick={() => {
                  if (!allowLineClick) return;
                  const targetMs = Math.max(0, line.timeMs - lyrics.offsetMs);
                  onSeek(targetMs);
                }}
                style={{
                  ...baseFontStyle,
                  fontSize: `${isActive ? typography.activeFontSize : typography.passiveFontSize}px`,
                  color: lineColor,
                  textShadow: useClipKaraoke
                    ? 'none'
                    : isActive
                      ? activeShadow
                      : passiveShadow,
                  opacity: isWithinVisibleLines ? 1 : 0,
                  transform: transformCss,
                  ...strokeStyle,
                }}
                className={`max-w-full origin-center rounded-md px-2 py-0.5 ${transitionClass} ${
                  allowLineClick
                    ? 'cursor-pointer hover:brightness-110'
                    : 'pointer-events-none cursor-default'
                }`}
              >
                {renderLineContent(line, index, isActive)}
              </button>
            );
          })}
        </div>
      </div>
    </div>
  );
}
