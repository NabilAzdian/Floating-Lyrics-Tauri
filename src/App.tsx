import { CSSProperties, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { LyricsView } from './components/LyricsView';
import { ManualSearchPopover } from './components/ManualSearchPopover';
import type {
  AppSettings,
  BridgeStatus,
  LrcLibRecord,
  LyricsState,
  MediaState,
  OverlayModeState,
  ResizeDirection,
} from './types/smtc';
import { findActiveLyricIndex, parseLrc } from './utils/lrc-parser';
import { DEFAULT_APP_SETTINGS, toRgba } from './utils/settings-defaults';

const INITIAL_MEDIA_STATE: MediaState = {
  title: '',
  artist: '',
  album: '',
  sourceAppId: '',
  availableSessions: [],
  thumbnailBase64: null,
  thumbnailKey: '',
  status: 'stopped',
  positionMs: 0,
  durationMs: 0,
  lastUpdatedUnixMs: Date.now(),
  playbackRate: 1,
  isAutoSelected: true,
  canSeek: false,
  canPrev: false,
  canNext: false,
};

const INITIAL_LYRICS_STATE: LyricsState = {
  trackKey: '',
  cleanTitle: '',
  cleanArtist: '',
  status: 'idle',
  syncedLyrics: null,
  plainLyrics: null,
  instrumental: false,
  offsetMs: 0,
  isManualOverride: false,
  matchedRecord: null,
  isJapanese: false,
  japaneseLines: {},
  translations: {},
  translationLang: null,
  translationLoading: false,
};

const INITIAL_MODE_STATE: OverlayModeState = {
  editMode: false,
  hardLocked: false,
  settingsOpen: false,
  overlayVisible: true,
  toastMessage: null,
  toastNonce: 0,
};

function formatTime(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  const seconds = totalSeconds % 60;

  const pad = (n: number) => String(n).padStart(2, '0');
  if (hours > 0) {
    return `${hours}:${pad(minutes)}:${pad(seconds)}`;
  }
  return `${minutes}:${pad(seconds)}`;
}

function formatOffset(offsetMs: number): string {
  if (offsetMs === 0) return '0ms';
  return `${offsetMs > 0 ? '+' : ''}${offsetMs}ms`;
}

function buildThumbnailSrc(base64: string | null): string | null {
  if (!base64) return null;
  if (base64.startsWith('data:')) return base64;

  let mime = 'image/png';
  if (base64.startsWith('/9j/')) mime = 'image/jpeg';
  else if (base64.startsWith('UklGR')) mime = 'image/webp';
  else if (base64.startsWith('R0lGOD')) mime = 'image/gif';

  return `data:${mime};base64,${base64}`;
}

export default function App() {
  const [media, setMedia] = useState<MediaState>(INITIAL_MEDIA_STATE);
  const [bridgeStatus, setBridgeStatus] = useState<BridgeStatus>('starting');
  const [lyrics, setLyrics] = useState<LyricsState>(INITIAL_LYRICS_STATE);
  const [mode, setMode] = useState<OverlayModeState>(INITIAL_MODE_STATE);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_APP_SETTINGS);
  const [activeIndex, setActiveIndex] = useState<number>(-1);
  const [searchOpen, setSearchOpen] = useState(false);
  const [visibleToast, setVisibleToast] = useState<string | null>(null);
  const [pointerInsideOverlay, setPointerInsideOverlay] = useState(false);
  const [isAutoHidden, setIsAutoHidden] = useState(false);

  const interactionModeRef = useRef<'drag' | 'resize' | null>(null);
  const progressBarRef = useRef<HTMLDivElement | null>(null);
  const progressFillRef = useRef<HTMLDivElement | null>(null);
  const elapsedTextRef = useRef<HTMLSpanElement | null>(null);

  const lastHoverSentRef = useRef<boolean | null>(null);
  const lastOverlayHoverSentRef = useRef<boolean | null>(null);
  const pointerInsideOverlayRef = useRef(false);
  const lastPointerPosRef = useRef<{ x: number; y: number } | null>(null);
  const lastSentRectsJsonRef = useRef<string>('');

  const positionMsRef = useRef(0);
  const lastElapsedSecRef = useRef(-1);
  const activeIndexRef = useRef(-1);
  const tickSubscribersRef = useRef(new Set<(effectivePosMs: number) => void>());

  const parsedLines = useMemo(() => {
    if (lyrics.status !== 'synced' || !lyrics.syncedLyrics) return [];
    return parseLrc(lyrics.syncedLyrics);
  }, [lyrics.status, lyrics.syncedLyrics]);

  const parsedLinesRef = useRef(parsedLines);
  parsedLinesRef.current = parsedLines;

  const offsetMsRef = useRef(lyrics.offsetMs);
  offsetMsRef.current = lyrics.offsetMs;

  const subscribeTick = useCallback((cb: (effectivePosMs: number) => void) => {
    tickSubscribersRef.current.add(cb);
    cb(Math.max(0, positionMsRef.current + offsetMsRef.current));
    return () => {
      tickSubscribersRef.current.delete(cb);
    };
  }, []);

  const reportInteractiveHover = useCallback((inside: boolean) => {
    if (lastHoverSentRef.current === inside) return;
    lastHoverSentRef.current = inside;
    window.smtcApi.setInteractiveHover(inside);
  }, []);

  const reportOverlayHover = useCallback((inside: boolean) => {
    if (lastOverlayHoverSentRef.current === inside) return;
    lastOverlayHoverSentRef.current = inside;
    window.smtcApi.setOverlayHover(inside);
  }, []);

  const clearHoverState = useCallback(() => {
    lastPointerPosRef.current = null;
    pointerInsideOverlayRef.current = false;
    setPointerInsideOverlay(false);
    reportOverlayHover(false);
    reportInteractiveHover(false);
  }, [reportOverlayHover, reportInteractiveHover]);

  useEffect(() => {
    let active = true;

    void window.smtcApi.getState().then((initial) => {
      if (active && initial) setMedia(initial);
    });

    void window.smtcApi.getBridgeStatus().then((initialStatus) => {
      if (active && initialStatus) setBridgeStatus(initialStatus);
    });

    void window.smtcApi.getLyricsState().then((initialLyrics) => {
      if (active && initialLyrics) setLyrics(initialLyrics);
    });

    void window.smtcApi.getOverlayMode().then((initialMode) => {
      if (active && initialMode) setMode(initialMode);
    });

    void window.smtcApi.getSettings().then((initialSettings) => {
      if (active && initialSettings) setSettings(initialSettings);
    });

    const unsubMedia = window.smtcApi.onStateChange((next) => setMedia(next));
    const unsubBridge = window.smtcApi.onBridgeStatusChange((nextStatus) =>
      setBridgeStatus(nextStatus)
    );
    const unsubLyrics = window.smtcApi.onLyricsStateChange((nextLyrics) => setLyrics(nextLyrics));
    const unsubMode = window.smtcApi.onOverlayModeChange((nextMode) => {
      setMode(nextMode);
      if (nextMode.hardLocked) {
        setSearchOpen(false);
        clearHoverState();
      }
    });
    const unsubCursorEnter = window.smtcApi.onCursorEnter(() => {
      if (mode.hardLocked || isAutoHidden) return;
      pointerInsideOverlayRef.current = true;
      setPointerInsideOverlay(true);
    });
    const unsubCursorLeft = window.smtcApi.onCursorLeft(() => {
      if (interactionModeRef.current !== null) return;
      clearHoverState();
    });
    const unsubSettings = window.smtcApi.onSettingsChange((nextSettings) => {
      setSettings(nextSettings);
    });

    return () => {
      active = false;
      unsubMedia();
      unsubBridge();
      unsubLyrics();
      unsubMode();
      unsubCursorEnter();
      unsubCursorLeft();
      unsubSettings();
    };
  }, [clearHoverState, mode.hardLocked, isAutoHidden]);

  // Toast visibility timer
  useEffect(() => {
    if (!mode.toastMessage || mode.toastNonce === 0) return;
    setVisibleToast(mode.toastMessage);
    const timer = window.setTimeout(() => {
      setVisibleToast(null);
    }, 2600);
    return () => window.clearTimeout(timer);
  }, [mode.toastMessage, mode.toastNonce]);

  const hasSession = Boolean(media.sourceAppId || media.title);

  // Auto-hide when paused/stopped or when no media active
  useEffect(() => {
    const shouldHideForNoMedia = settings.general.autoHideWhenNoMedia && !hasSession;
    const shouldHideForPause =
      settings.general.autoHideOnPause && media.status !== 'playing';

    if ((!shouldHideForNoMedia && !shouldHideForPause) || mode.editMode || searchOpen) {
      setIsAutoHidden(false);
      return;
    }

    const delayMs = shouldHideForNoMedia
      ? 1200
      : Math.max(1000, settings.general.autoHideDelaySec * 1000);

    const timer = window.setTimeout(() => {
      setIsAutoHidden(true);
      reportInteractiveHover(false);
    }, delayMs);

    return () => window.clearTimeout(timer);
  }, [
    settings.general.autoHideOnPause,
    settings.general.autoHideWhenNoMedia,
    settings.general.autoHideDelaySec,
    media.status,
    hasSession,
    mode.editMode,
    searchOpen,
    reportInteractiveHover,
  ]);

  const applyPositionToDom = useCallback(
    (posMs: number, durationMs: number) => {
      positionMsRef.current = posMs;

      if (progressFillRef.current) {
        const ratio = durationMs > 0 ? Math.min(1, Math.max(0, posMs / durationMs)) : 0;
        progressFillRef.current.style.width = `${(ratio * 100).toFixed(2)}%`;
      }

      const sec = Math.max(0, Math.floor(posMs / 1000));
      if (elapsedTextRef.current && sec !== lastElapsedSecRef.current) {
        lastElapsedSecRef.current = sec;
        elapsedTextRef.current.textContent = formatTime(posMs);
      }

      const effectivePosMs = Math.max(0, posMs + offsetMsRef.current);
      const lines = parsedLinesRef.current;
      const nextIdx = lines.length > 0 ? findActiveLyricIndex(lines, effectivePosMs) : -1;
      if (nextIdx !== activeIndexRef.current) {
        activeIndexRef.current = nextIdx;
        setActiveIndex(nextIdx);
      }

      if (tickSubscribersRef.current.size > 0) {
        for (const cb of tickSubscribersRef.current) {
          cb(effectivePosMs);
        }
      }
    },
    []
  );

  // Zero-re-render 60fps rAF loop with playbackRate support
  useEffect(() => {
    const clampPos = (rawMs: number) => {
      if (media.durationMs > 0) {
        return Math.min(Math.max(0, rawMs), media.durationMs);
      }
      return Math.max(0, rawMs);
    };

    const rate =
      typeof media.playbackRate === 'number' &&
      Number.isFinite(media.playbackRate) &&
      media.playbackRate > 0
        ? media.playbackRate
        : 1;

    if (media.status !== 'playing' || isAutoHidden || !mode.overlayVisible) {
      applyPositionToDom(clampPos(media.positionMs), media.durationMs);
      return;
    }

    let frameId = 0;
    const tick = () => {
      const elapsedSinceUpdate = Math.max(0, Date.now() - media.lastUpdatedUnixMs);
      const interpolated = media.positionMs + elapsedSinceUpdate * rate;
      applyPositionToDom(clampPos(interpolated), media.durationMs);
      frameId = window.requestAnimationFrame(tick);
    };

    frameId = window.requestAnimationFrame(tick);
    return () => {
      window.cancelAnimationFrame(frameId);
    };
  }, [
    media.status,
    media.positionMs,
    media.durationMs,
    media.lastUpdatedUnixMs,
    media.playbackRate,
    settings.layout.showProgressBar,
    isAutoHidden,
    mode.overlayVisible,
    parsedLines,
    lyrics.offsetMs,
    applyPositionToDom,
  ]);

  // Smart click-through hit-testing + hover-only controls + blur/mouseleave safety
  useEffect(() => {
    const evaluatePoint = (clientX: number, clientY: number) => {
      if (mode.hardLocked || isAutoHidden) {
        clearHoverState();
        return;
      }

      pointerInsideOverlayRef.current = true;
      setPointerInsideOverlay(true);
      reportOverlayHover(true);

      if (interactionModeRef.current !== null || mode.editMode) {
        reportInteractiveHover(true);
        return;
      }
      const el = document.elementFromPoint(clientX, clientY);
      const isInteractive = Boolean(el?.closest('[data-interactive="true"]'));
      reportInteractiveHover(isInteractive);
    };

    const handlePointerMove = (e: PointerEvent) => {
      lastPointerPosRef.current = { x: e.clientX, y: e.clientY };

      if (interactionModeRef.current === 'drag') {
        window.smtcApi.updateDrag();
        return;
      }
      if (interactionModeRef.current === 'resize') {
        window.smtcApi.updateResize();
        return;
      }

      evaluatePoint(e.clientX, e.clientY);
    };

    const handlePointerUp = () => {
      if (interactionModeRef.current === 'drag') {
        interactionModeRef.current = null;
        window.smtcApi.endDrag();
      } else if (interactionModeRef.current === 'resize') {
        interactionModeRef.current = null;
        window.smtcApi.endResize();
      }
      if (lastPointerPosRef.current) {
        evaluatePoint(lastPointerPosRef.current.x, lastPointerPosRef.current.y);
      }
    };

    const handleDocMouseLeave = () => {
      if (interactionModeRef.current !== null) return;
      clearHoverState();
    };

    const handleWindowBlur = () => {
      if (interactionModeRef.current === 'drag') {
        interactionModeRef.current = null;
        window.smtcApi.endDrag();
      } else if (interactionModeRef.current === 'resize') {
        interactionModeRef.current = null;
        window.smtcApi.endResize();
      }
      clearHoverState();
    };

    window.addEventListener('pointermove', handlePointerMove);
    window.addEventListener('pointerup', handlePointerUp);
    window.addEventListener('pointercancel', handlePointerUp);
    window.addEventListener('blur', handleWindowBlur);
    document.documentElement.addEventListener('mouseleave', handleDocMouseLeave);

    if (mode.hardLocked || isAutoHidden) {
      clearHoverState();
    } else if (pointerInsideOverlayRef.current && lastPointerPosRef.current) {
      evaluatePoint(lastPointerPosRef.current.x, lastPointerPosRef.current.y);
    }

    return () => {
      window.removeEventListener('pointermove', handlePointerMove);
      window.removeEventListener('pointerup', handlePointerUp);
      window.removeEventListener('pointercancel', handlePointerUp);
      window.removeEventListener('blur', handleWindowBlur);
      document.documentElement.removeEventListener('mouseleave', handleDocMouseLeave);
    };
  }, [
    mode.editMode,
    mode.hardLocked,
    isAutoHidden,
    searchOpen,
    reportInteractiveHover,
    reportOverlayHover,
    clearHoverState,
  ]);

  // Report interactive element rects to Rust so WS_EX_TRANSPARENT hit-testing works natively
  useEffect(() => {
    let rafId = 0;
    const syncRects = () => {
      const nodes = document.querySelectorAll('[data-interactive="true"]');
      const rects = Array.from(nodes)
        .map((el) => {
          const r = el.getBoundingClientRect();
          return { x: r.left, y: r.top, width: r.width, height: r.height };
        })
        .filter((r) => r.width > 0 && r.height > 0);
      const serialized = JSON.stringify(rects);
      if (serialized === lastSentRectsJsonRef.current) return;
      lastSentRectsJsonRef.current = serialized;
      window.smtcApi.setInteractiveRects(rects);
    };

    const scheduleSync = () => {
      if (rafId) window.cancelAnimationFrame(rafId);
      rafId = window.requestAnimationFrame(syncRects);
    };

    scheduleSync();
    const observer = new ResizeObserver(scheduleSync);
    observer.observe(document.body);
    window.addEventListener('resize', scheduleSync);

    return () => {
      if (rafId) window.cancelAnimationFrame(rafId);
      observer.disconnect();
      window.removeEventListener('resize', scheduleSync);
    };
  }, [
    mode.editMode,
    mode.hardLocked,
    isAutoHidden,
    searchOpen,
    pointerInsideOverlay,
    settings.layout,
    media.availableSessions.length,
    media.canSeek,
    media.durationMs,
    bridgeStatus,
  ]);

  const coverSrc = useMemo(() => buildThumbnailSrc(media.thumbnailBase64), [media.thumbnailBase64]);

  const activeSessionName = useMemo(() => {
    const match = media.availableSessions.find((s) => s.id === media.sourceAppId);
    return match?.name ?? (media.sourceAppId || 'No source');
  }, [media.availableSessions, media.sourceAppId]);

  const defaultSearchQuery = useMemo(() => {
    const artist = lyrics.cleanArtist || media.artist;
    const title = lyrics.cleanTitle || media.title;
    return `${artist} ${title}`.trim();
  }, [lyrics.cleanArtist, lyrics.cleanTitle, media.artist, media.title]);

  const handleContainerPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!mode.editMode || mode.hardLocked || e.button !== 0) return;
    const target = e.target as HTMLElement;
    if (target.closest('button, select, option, input, [data-no-drag="true"]')) {
      return;
    }
    e.currentTarget.setPointerCapture(e.pointerId);
    interactionModeRef.current = 'drag';
    window.smtcApi.startDrag();
  };

  const handleResizePointerDown = (
    e: React.PointerEvent<HTMLDivElement>,
    direction: ResizeDirection
  ) => {
    if (!mode.editMode || mode.hardLocked || e.button !== 0) return;
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    interactionModeRef.current = 'resize';
    window.smtcApi.startResize(direction);
  };

  const handleSeekMs = useCallback(
    (targetMs: number) => {
      if (mode.hardLocked || !media.canSeek || media.durationMs <= 0) return;
      const clamped = Math.min(Math.max(0, Math.round(targetMs)), media.durationMs);
      applyPositionToDom(clamped, media.durationMs);
      window.smtcApi.sendCommand({ type: 'seek', positionMs: clamped });
    },
    [mode.hardLocked, media.canSeek, media.durationMs, applyPositionToDom]
  );

  const handleSeekClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (mode.hardLocked || !media.canSeek || media.durationMs <= 0 || !progressBarRef.current) {
      return;
    }
    const rect = progressBarRef.current.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
    handleSeekMs(ratio * media.durationMs);
  };

  const handleAdjustOffset = (deltaMs: number) => {
    if (!hasSession) return;
    void window.smtcApi.adjustLyricsOffset(deltaMs).then(setLyrics);
  };

  const handleResetOffset = () => {
    if (!hasSession) return;
    void window.smtcApi.resetLyricsOffset().then(setLyrics);
  };

  const handleSelectManualLyric = (record: LrcLibRecord) => {
    void window.smtcApi.selectManualLyric(record).then((next) => {
      setLyrics(next);
      setSearchOpen(false);
    });
  };

  const isInteractiveDisabled = mode.hardLocked || isAutoHidden;
  const { appearance, layout } = settings;
  const { visibleControls } = layout;

  const hasVisibleBg = appearance.backgroundColor.alpha > 0;
  const containerStyle: CSSProperties = {
    borderRadius: `${appearance.borderRadius}px`,
    backgroundColor: hasVisibleBg
      ? toRgba(appearance.backgroundColor)
      : mode.editMode && !mode.hardLocked
        ? 'rgba(9, 9, 11, 0.35)'
        : 'transparent',
    backdropFilter:
      hasVisibleBg && appearance.backdropBlur > 0
        ? `blur(${appearance.backdropBlur}px)`
        : undefined,
  };

  const showBridgeWarning = bridgeStatus === 'failed' || bridgeStatus === 'missing';

  const showControlsNow =
    layout.controlsVisibility === 'always' ||
    mode.editMode ||
    searchOpen ||
    showBridgeWarning ||
    (pointerInsideOverlay && !mode.hardLocked);

  const anyUtilityButtons =
    visibleControls.offset ||
    visibleControls.search ||
    visibleControls.edit ||
    visibleControls.lock ||
    visibleControls.settings;

  const anyTransportButtons =
    visibleControls.prev || visibleControls.playPause || visibleControls.next;

  const hiddenSlideClass =
    layout.controlsPosition === 'top' ? '-translate-y-2' : 'translate-y-2';

  const controlsPanel = (
    <div
      className={`flex flex-col gap-1 transition-all duration-250 ease-out ${
        showControlsNow
          ? 'translate-y-0 opacity-100'
          : `pointer-events-none opacity-0 ${hiddenSlideClass}`
      }`}
    >
      {/* Utility & Source Row */}
      {(mode.editMode || layout.showSourceSelector || anyUtilityButtons || showBridgeWarning) && (
        <div className="flex flex-wrap items-center justify-between gap-1.5">
          <div className="flex min-w-0 items-center gap-1.5">
            {mode.editMode && (
              <span className="rounded-full bg-sky-400/25 px-2 py-0.5 text-[10px] font-semibold tracking-wide text-sky-200 ring-1 ring-sky-300/50 backdrop-blur-sm">
                Edit Mode
              </span>
            )}

            {showBridgeWarning && (
              <button
                type="button"
                data-interactive={!isInteractiveDisabled ? 'true' : undefined}
                data-no-drag="true"
                onClick={() => window.smtcApi.restartBridge()}
                title="Klik untuk mencoba menjalankan ulang SMTC Bridge"
                className="rounded-full border border-rose-400/40 bg-rose-500/25 px-2 py-0.5 text-[10px] font-medium text-rose-100 backdrop-blur-sm transition hover:bg-rose-500/40"
              >
                {bridgeStatus === 'missing' ? 'Bridge hilang' : 'Bridge terputus — Coba lagi'}
              </button>
            )}

            {layout.showSourceSelector &&
              (media.availableSessions.length > 0 ? (
                <select
                  data-interactive={!isInteractiveDisabled && showControlsNow ? 'true' : undefined}
                  data-no-drag="true"
                  disabled={isInteractiveDisabled}
                  aria-label="Pilih sumber audio"
                  value={media.isAutoSelected ? '' : media.sourceAppId}
                  onChange={(e) =>
                    window.smtcApi.sendCommand({
                      type: 'selectSession',
                      sourceAppId: e.target.value,
                    })
                  }
                  className="text-shadow-sunamu-soft max-w-[140px] cursor-pointer truncate rounded-full border border-white/15 bg-black/35 px-2 py-0.5 text-[10px] font-medium text-white outline-none transition hover:bg-black/55"
                >
                  <option value="" className="bg-zinc-900 text-zinc-100">
                    Auto ({activeSessionName})
                  </option>
                  {media.availableSessions.map((session) => (
                    <option
                      key={session.id}
                      value={session.id}
                      className="bg-zinc-900 text-zinc-100"
                    >
                      Kunci: {session.name}
                    </option>
                  ))}
                </select>
              ) : (
                <span className="text-shadow-sunamu-soft max-w-[120px] truncate px-1 text-[10px] font-medium text-white/80">
                  {activeSessionName}
                </span>
              ))}
          </div>

          {anyUtilityButtons && (
            <div
              data-interactive={!isInteractiveDisabled && showControlsNow ? 'true' : undefined}
              data-no-drag="true"
              className={`flex shrink-0 items-center gap-1 rounded-full bg-black/25 px-1.5 py-0.5 backdrop-blur-[2px] transition-opacity duration-200 ${
                showControlsNow ? 'opacity-100' : 'pointer-events-none opacity-0'
              }`}
            >
              {visibleControls.offset && (
                <>
                  <div className="flex items-center text-[10px]">
                    <button
                      type="button"
                      disabled={isInteractiveDisabled || !hasSession}
                      onClick={() => handleAdjustOffset(-250)}
                      title="Mundurkan sinkronisasi lirik 250ms"
                      className="text-shadow-sunamu-soft rounded-l-full px-1.5 py-0.5 text-white/85 transition hover:bg-white/15 hover:text-white disabled:opacity-35"
                    >
                      -250ms
                    </button>
                    <button
                      type="button"
                      disabled={isInteractiveDisabled || !hasSession}
                      onClick={handleResetOffset}
                      title="Klik untuk reset offset ke 0ms"
                      className={`text-shadow-sunamu-soft min-w-[36px] px-1 py-0.5 text-center font-mono tabular-nums transition hover:bg-white/15 disabled:opacity-35 ${
                        lyrics.offsetMs !== 0 ? 'text-emerald-300' : 'text-white/90'
                      }`}
                    >
                      {formatOffset(lyrics.offsetMs)}
                    </button>
                    <button
                      type="button"
                      disabled={isInteractiveDisabled || !hasSession}
                      onClick={() => handleAdjustOffset(250)}
                      title="Majukan sinkronisasi lirik 250ms"
                      className="text-shadow-sunamu-soft rounded-r-full px-1.5 py-0.5 text-white/85 transition hover:bg-white/15 hover:text-white disabled:opacity-35"
                    >
                      +250ms
                    </button>
                  </div>
                  {(visibleControls.search ||
                    visibleControls.edit ||
                    visibleControls.lock ||
                    visibleControls.settings) && <span className="h-3 w-px bg-white/15" />}
                </>
              )}

              {visibleControls.search && (
                <button
                  type="button"
                  disabled={isInteractiveDisabled || !hasSession}
                  onClick={() => setSearchOpen((prev) => !prev)}
                  title="Cari lirik manual"
                  className={`text-shadow-sunamu-soft rounded-full px-1.5 py-0.5 text-[10px] font-medium transition disabled:opacity-35 ${
                    searchOpen
                      ? 'bg-white text-zinc-950 [text-shadow:none]'
                      : 'text-white/90 hover:bg-white/15'
                  }`}
                >
                  Search
                </button>
              )}

              {visibleControls.edit && (
                <button
                  type="button"
                  disabled={isInteractiveDisabled}
                  onClick={() => window.smtcApi.toggleEditMode()}
                  title="Toggle Edit Mode (Ctrl+Shift+E)"
                  className={`text-shadow-sunamu-soft rounded-full px-1.5 py-0.5 text-[10px] font-medium transition disabled:opacity-35 ${
                    mode.editMode
                      ? 'bg-sky-400 text-zinc-950 [text-shadow:none]'
                      : 'text-white/90 hover:bg-white/15'
                  }`}
                >
                  Edit
                </button>
              )}

              {visibleControls.lock && (
                <button
                  type="button"
                  disabled={isInteractiveDisabled}
                  onClick={() => window.smtcApi.toggleHardLock()}
                  title="Toggle Hard Lock (Ctrl+Shift+L)"
                  className="text-shadow-sunamu-soft rounded-full px-1.5 py-0.5 text-[10px] font-medium text-white/90 transition hover:bg-white/15 disabled:opacity-35"
                >
                  Lock
                </button>
              )}

              {visibleControls.settings && (
                <button
                  type="button"
                  disabled={isInteractiveDisabled}
                  onClick={() => window.smtcApi.toggleSettings()}
                  title="Settings"
                  className={`text-shadow-sunamu-soft rounded-full px-1.5 py-0.5 text-[10px] font-medium transition disabled:opacity-35 ${
                    mode.settingsOpen
                      ? 'bg-white text-zinc-950 [text-shadow:none]'
                      : 'text-white/90 hover:bg-white/15'
                  }`}
                >
                  Settings
                </button>
              )}

              <button
                type="button"
                disabled={isInteractiveDisabled}
                onClick={() => window.smtcApi.closeWindow()}
                title="Tutup Floating Lyrics"
                aria-label="Tutup Floating Lyrics"
                className="text-shadow-sunamu-soft rounded-full px-1.5 py-0.5 text-[10px] font-medium text-white/75 transition hover:bg-rose-500/35 hover:text-rose-200 disabled:opacity-35"
              >
                ✕
              </button>
            </div>
          )}
        </div>
      )}

      {/* Media Info + Transport Row */}
      {(layout.showCoverArt || layout.showTrackInfo || anyTransportButtons) && (
        <div className="flex items-center gap-2">
          {layout.showCoverArt && (
            <div
              style={{
                width: `${layout.coverArtSize}px`,
                height: `${layout.coverArtSize}px`,
                borderRadius: `${layout.coverArtRadius}px`,
              }}
              className="icon-shadow-sunamu relative shrink-0 overflow-hidden bg-black/25 ring-1 ring-white/20"
            >
              {coverSrc ? (
                <img
                  src={coverSrc}
                  alt={media.title || 'Cover art'}
                  draggable={false}
                  className="h-full w-full object-cover"
                />
              ) : (
                <div className="flex h-full w-full items-center justify-center text-white/70">
                  <svg viewBox="0 0 24 24" className="h-4 w-4 fill-current" aria-hidden="true">
                    <path d="M12 3v10.55c-.59-.34-1.27-.55-2-.55-2.21 0-4 1.79-4 4s1.79 4 4 4 4-1.79 4-4V7h4V3h-6z" />
                  </svg>
                </div>
              )}
            </div>
          )}

          {layout.showTrackInfo ? (
            <div className="min-w-0 flex-1">
              <div className="text-shadow-sunamu truncate text-xs font-semibold leading-tight text-white">
                {media.title || 'Tidak ada media aktif'}
              </div>
              <div className="text-shadow-sunamu-soft mt-0.5 truncate text-[11px] text-white/85">
                {media.artist ||
                  (hasSession ? 'Artis tidak diketahui' : 'Menunggu media player aktif')}
              </div>
            </div>
          ) : (
            <div className="flex-1" />
          )}

          {anyTransportButtons && (
            <div
              data-interactive={!isInteractiveDisabled && showControlsNow ? 'true' : undefined}
              data-no-drag="true"
              className={`flex shrink-0 items-center gap-0.5 rounded-full bg-black/25 px-1 py-0.5 backdrop-blur-[2px] transition-opacity duration-200 ${
                showControlsNow ? 'opacity-100' : 'pointer-events-none opacity-0'
              }`}
            >
              {visibleControls.prev && (
                <button
                  type="button"
                  disabled={isInteractiveDisabled || !hasSession || !media.canPrev}
                  onClick={() => window.smtcApi.sendCommand({ type: 'prev' })}
                  title="Sebelumnya"
                  className="icon-shadow-sunamu flex h-7 w-7 items-center justify-center rounded-full text-white/90 transition hover:bg-white/15 active:scale-95 disabled:cursor-not-allowed disabled:opacity-30"
                >
                  <svg viewBox="0 0 24 24" className="h-3.5 w-3.5 fill-current" aria-hidden="true">
                    <path d="M6 6h2v12H6zm3.5 6 8.5 6V6z" />
                  </svg>
                </button>
              )}

              {visibleControls.playPause && (
                <button
                  type="button"
                  disabled={isInteractiveDisabled || !hasSession}
                  onClick={() => window.smtcApi.sendCommand({ type: 'toggle' })}
                  title={media.status === 'playing' ? 'Jeda' : 'Putar'}
                  className="flex h-7 w-7 items-center justify-center rounded-full bg-white/95 text-zinc-950 shadow-md transition hover:scale-105 active:scale-95 disabled:cursor-not-allowed disabled:opacity-35"
                >
                  {media.status === 'playing' ? (
                    <svg viewBox="0 0 24 24" className="h-3.5 w-3.5 fill-current" aria-hidden="true">
                      <path d="M6 5h4v14H6zm8 0h4v14h-4z" />
                    </svg>
                  ) : (
                    <svg viewBox="0 0 24 24" className="ml-0.5 h-3.5 w-3.5 fill-current" aria-hidden="true">
                      <path d="M8 5v14l11-7z" />
                    </svg>
                  )}
                </button>
              )}

              {visibleControls.next && (
                <button
                  type="button"
                  disabled={isInteractiveDisabled || !hasSession || !media.canNext}
                  onClick={() => window.smtcApi.sendCommand({ type: 'next' })}
                  title="Berikutnya"
                  className="icon-shadow-sunamu flex h-7 w-7 items-center justify-center rounded-full text-white/90 transition hover:bg-white/15 active:scale-95 disabled:cursor-not-allowed disabled:opacity-30"
                >
                  <svg viewBox="0 0 24 24" className="h-3.5 w-3.5 fill-current" aria-hidden="true">
                    <path d="M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z" />
                  </svg>
                </button>
              )}
            </div>
          )}
        </div>
      )}

      {/* Progress Bar Row */}
      {layout.showProgressBar && (
        <div className="flex items-center gap-2">
          <span
            ref={elapsedTextRef}
            className="text-shadow-sunamu-soft w-8 text-right font-mono text-[10px] tabular-nums text-white/90"
          >
            {formatTime(media.positionMs)}
          </span>

          <div
            ref={progressBarRef}
            data-interactive={!isInteractiveDisabled && showControlsNow ? 'true' : undefined}
            data-no-drag="true"
            onClick={handleSeekClick}
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={media.durationMs}
            aria-valuenow={Math.round(media.positionMs)}
            className={`relative flex h-3 flex-1 items-center ${
              !isInteractiveDisabled && media.canSeek && media.durationMs > 0
                ? 'cursor-pointer'
                : 'cursor-default'
            }`}
          >
            <div className="h-1 w-full overflow-hidden rounded-full bg-white/25 shadow-[0_1px_4px_rgba(0,0,0,0.8)]">
              <div
                ref={progressFillRef}
                className="h-full rounded-full"
                style={{
                  width: '0%',
                  backgroundColor: toRgba(appearance.progressAccentColor),
                }}
              />
            </div>
          </div>

          <span className="text-shadow-sunamu-soft w-8 font-mono text-[10px] tabular-nums text-white/80">
            {formatTime(media.durationMs)}
          </span>
        </div>
      )}
    </div>
  );

  return (
    <div
      className={`relative h-full w-full p-1.5 transition-opacity duration-300 ${
        isInteractiveDisabled ? 'pointer-events-none' : ''
      } ${isAutoHidden ? 'opacity-0' : 'opacity-100'}`}
    >
      <div
        data-interactive={mode.editMode && !mode.hardLocked ? 'true' : undefined}
        onPointerDown={handleContainerPointerDown}
        style={containerStyle}
        className={`relative flex h-full w-full flex-col justify-between gap-1.5 px-2.5 py-2 text-white transition-colors duration-200 ${
          mode.editMode && !mode.hardLocked
            ? 'cursor-move border border-dashed border-sky-300/85 shadow-[0_0_0_1px_rgba(56,189,248,0.2)]'
            : 'border border-transparent'
        }`}
      >
        {/* Edit Mode Resize Handles */}
        {mode.editMode && !mode.hardLocked && (
          <>
            <div
              data-no-drag="true"
              onPointerDown={(e) => handleResizePointerDown(e, 'n')}
              className="absolute inset-x-3 -top-1 z-40 h-2 cursor-ns-resize"
            />
            <div
              data-no-drag="true"
              onPointerDown={(e) => handleResizePointerDown(e, 's')}
              className="absolute inset-x-3 -bottom-1 z-40 h-2 cursor-ns-resize"
            />
            <div
              data-no-drag="true"
              onPointerDown={(e) => handleResizePointerDown(e, 'w')}
              className="absolute inset-y-3 -left-1 z-40 w-2 cursor-ew-resize"
            />
            <div
              data-no-drag="true"
              onPointerDown={(e) => handleResizePointerDown(e, 'e')}
              className="absolute inset-y-3 -right-1 z-40 w-2 cursor-ew-resize"
            />
            <div
              data-no-drag="true"
              onPointerDown={(e) => handleResizePointerDown(e, 'nw')}
              className="absolute -top-1 -left-1 z-50 h-3 w-3 cursor-nwse-resize rounded-tl-md border-t-2 border-l-2 border-sky-300"
            />
            <div
              data-no-drag="true"
              onPointerDown={(e) => handleResizePointerDown(e, 'ne')}
              className="absolute -top-1 -right-1 z-50 h-3 w-3 cursor-nesw-resize rounded-tr-md border-t-2 border-r-2 border-sky-300"
            />
            <div
              data-no-drag="true"
              onPointerDown={(e) => handleResizePointerDown(e, 'sw')}
              className="absolute -bottom-1 -left-1 z-50 h-3 w-3 cursor-nesw-resize rounded-bl-md border-b-2 border-l-2 border-sky-300"
            />
            <div
              data-no-drag="true"
              onPointerDown={(e) => handleResizePointerDown(e, 'se')}
              className="absolute -right-1 -bottom-1 z-50 h-3 w-3 cursor-nwse-resize rounded-br-md border-r-2 border-b-2 border-sky-300"
            />
          </>
        )}

        <div
          style={{ zoom: layout.scale }}
          className="flex min-h-0 flex-1 flex-col justify-between gap-1.5"
        >
          {layout.controlsPosition === 'top' && controlsPanel}

          {/* Lyrics Viewport */}
          <div className="min-h-0 flex-1">
            <LyricsView
              lyrics={lyrics}
              parsedLines={parsedLines}
              activeIndex={activeIndex}
              subscribeTick={subscribeTick}
              settings={settings}
              canSeek={media.canSeek}
              editMode={mode.editMode}
              hardLocked={mode.hardLocked}
              onSeek={handleSeekMs}
              onOpenSearch={() => setSearchOpen(true)}
            />
          </div>

          {layout.controlsPosition === 'bottom' && controlsPanel}
        </div>

        {/* Manual Search Popover */}
        {searchOpen && !mode.hardLocked && (
          <ManualSearchPopover
            initialQuery={defaultSearchQuery}
            onSelect={handleSelectManualLyric}
            onClose={() => setSearchOpen(false)}
          />
        )}

        {/* Temporary Lock / Mode Toast */}
        {visibleToast && (
          <div className="pointer-events-none absolute top-2 left-1/2 z-50 -translate-x-1/2 rounded-full border border-white/20 bg-zinc-950/85 px-3 py-1 text-[11px] font-medium whitespace-nowrap text-white shadow-lg backdrop-blur-md">
            {visibleToast}
          </div>
        )}
      </div>
    </div>
  );
}
