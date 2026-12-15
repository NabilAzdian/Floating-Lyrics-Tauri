export type PlaybackStatus = 'playing' | 'paused' | 'stopped';

export type BridgeStatus = 'starting' | 'connected' | 'restarting' | 'failed' | 'missing';

export interface MediaSessionOption {
  id: string;
  name: string;
}

export interface MediaState {
  title: string;
  artist: string;
  album: string;
  sourceAppId: string;
  availableSessions: MediaSessionOption[];
  thumbnailBase64: string | null;
  thumbnailKey: string;
  status: PlaybackStatus;
  positionMs: number;
  durationMs: number;
  lastUpdatedUnixMs: number;
  playbackRate: number;
  isAutoSelected: boolean;
  canSeek: boolean;
  canPrev: boolean;
  canNext: boolean;
}

export type SmtcCommand =
  | { type: 'toggle' }
  | { type: 'play' }
  | { type: 'pause' }
  | { type: 'next' }
  | { type: 'prev' }
  | { type: 'seek'; positionMs: number }
  | { type: 'selectSession'; sourceAppId: string }
  | { type: 'setIgnoredApps'; sourceAppIds: string[] }
  | { type: 'refresh' };

export type ResizeDirection = 'n' | 's' | 'e' | 'w' | 'ne' | 'nw' | 'se' | 'sw';

export interface OverlayModeState {
  editMode: boolean;
  hardLocked: boolean;
  settingsOpen: boolean;
  overlayVisible: boolean;
  toastMessage: string | null;
  toastNonce: number;
}

export type LyricsStatus =
  | 'idle'
  | 'loading'
  | 'synced'
  | 'plain'
  | 'instrumental'
  | 'not-found'
  | 'error';

export interface LyricWord {
  text: string;
  startMs: number;
  endMs: number;
}

export interface LyricLine {
  timeMs: number;
  text: string;
  words?: LyricWord[];
}

export interface JapaneseLineData {
  kana: string;
  romaji: string;
  kanaWords: string[];
  romajiWords: string[];
}

export interface LrcLibRecord {
  id: number;
  trackName: string;
  artistName: string;
  albumName: string;
  duration: number;
  instrumental: boolean;
  plainLyrics: string | null;
  syncedLyrics: string | null;
}

export interface LyricsState {
  trackKey: string;
  cleanTitle: string;
  cleanArtist: string;
  status: LyricsStatus;
  syncedLyrics: string | null;
  plainLyrics: string | null;
  instrumental: boolean;
  offsetMs: number;
  isManualOverride: boolean;
  matchedRecord: LrcLibRecord | null;
  isJapanese: boolean;
  japaneseLines: Record<number, JapaneseLineData>;
  translations: Record<number, string>;
  translationLang: string | null;
  translationLoading: boolean;
  errorMessage?: string;
}

export interface ColorAlpha {
  color: string;
  alpha: number;
}

export type LyricTransitionStyle = 'fade' | 'slide' | 'scale' | 'none';
export type TextAlignOption = 'left' | 'center' | 'right';
export type ControlsVisibility = 'always' | 'hover';
export type ControlsPosition = 'top' | 'bottom';
export type VisibleLinesCount = 1 | 3 | 5 | 7;
export type FontWeightOption = '400' | '500' | '600' | '700' | '800';
export type JapaneseTopLineOption = 'kana' | 'original' | 'none';
export type KaraokeMode = 'auto' | 'real' | 'off';
export type TranslateTargetLang = 'id' | 'en' | 'ms' | 'ja' | 'ko';

export interface VisibleControlsConfig {
  prev: boolean;
  playPause: boolean;
  next: boolean;
  offset: boolean;
  search: boolean;
  edit: boolean;
  lock: boolean;
  settings: boolean;
}

export interface AppSettings {
  typography: {
    fontFamily: string;
    activeFontSize: number;
    passiveFontSize: number;
    fontWeight: FontWeightOption;
    lineHeight: number;
    letterSpacing: number;
    textAlign: TextAlignOption;
    visibleLines: VisibleLinesCount;
  };
  appearance: {
    activeTextColor: ColorAlpha;
    upcomingTextColor: ColorAlpha;
    passedTextColor: ColorAlpha;
    progressAccentColor: ColorAlpha;
    textShadowIntensity: number;
    textStrokeEnabled: boolean;
    textStrokeWidth: number;
    activeGlowEnabled: boolean;
    backgroundColor: ColorAlpha;
    borderRadius: number;
    backdropBlur: number;
  };
  layout: {
    showCoverArt: boolean;
    coverArtSize: number;
    coverArtRadius: number;
    showTrackInfo: boolean;
    showProgressBar: boolean;
    showSourceSelector: boolean;
    controlsVisibility: ControlsVisibility;
    controlsPosition: ControlsPosition;
    visibleControls: VisibleControlsConfig;
    overlayWidth: number;
    overlayHeight: number;
    scale: number;
  };
  general: {
    lyricTransition: LyricTransitionStyle;
    karaokeMode: KaraokeMode;
    autoHideOnPause: boolean;
    autoHideWhenNoMedia: boolean;
    autoHideDelaySec: number;
    launchOnStartup: boolean;
  };
  language: {
    autoRomaji: boolean;
    japaneseTopLine: JapaneseTopLineOption;
    translateEnabled: boolean;
    translateTargetLang: TranslateTargetLang;
  };
}

export interface InteractiveRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface SmtcApi {
  getState: () => Promise<MediaState>;
  sendCommand: (command: SmtcCommand) => void;
  onStateChange: (callback: (state: MediaState) => void) => () => void;
  getBridgeStatus: () => Promise<BridgeStatus>;
  onBridgeStatusChange: (callback: (status: BridgeStatus) => void) => () => void;
  restartBridge: () => void;
  getLyricsState: () => Promise<LyricsState>;
  onLyricsStateChange: (callback: (state: LyricsState) => void) => () => void;
  adjustLyricsOffset: (deltaMs: number) => Promise<LyricsState>;
  resetLyricsOffset: () => Promise<LyricsState>;
  searchLyrics: (query: string) => Promise<LrcLibRecord[]>;
  selectManualLyric: (record: LrcLibRecord) => Promise<LyricsState>;
  getOverlayMode: () => Promise<OverlayModeState>;
  onOverlayModeChange: (callback: (mode: OverlayModeState) => void) => () => void;
  setInteractiveHover: (inside: boolean) => void;
  setOverlayHover: (inside: boolean) => void;
  setInteractiveRects: (rects: InteractiveRect[]) => void;
  onCursorEnter: (callback: () => void) => () => void;
  onCursorLeft: (callback: () => void) => () => void;
  toggleEditMode: () => void;
  toggleHardLock: () => void;
  toggleOverlayVisibility: () => void;
  toggleSettings: (open?: boolean) => void;
  resetWindowPosition: () => void;
  getSettings: () => Promise<AppSettings>;
  updateSettings: (settings: AppSettings) => void;
  resetSettings: () => Promise<AppSettings>;
  onSettingsChange: (callback: (settings: AppSettings) => void) => () => void;
  getInstalledFonts: () => Promise<string[]>;
  startDrag: () => void;
  updateDrag: () => void;
  endDrag: () => void;
  startResize: (direction: ResizeDirection) => void;
  updateResize: () => void;
  endResize: () => void;
  closeWindow: () => void;
}

declare global {
  interface Window {
    smtcApi: SmtcApi;
  }
}
