import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type {
  AppSettings,
  BridgeStatus,
  InteractiveRect,
  LrcLibRecord,
  LyricsState,
  MediaState,
  OverlayModeState,
  ResizeDirection,
  SmtcApi,
  SmtcCommand,
} from './types/smtc';

function subscribeEvent<T>(eventName: string, callback: (payload: T) => void): () => void {
  let unlistenFn: (() => void) | null = null;
  let disposed = false;

  void listen<T>(eventName, (event) => {
    if (!disposed) {
      callback(event.payload);
    }
  }).then((unlisten) => {
    if (disposed) {
      unlisten();
    } else {
      unlistenFn = unlisten;
    }
  });

  return () => {
    disposed = true;
    if (unlistenFn) {
      unlistenFn();
      unlistenFn = null;
    }
  };
}

const api: SmtcApi = {
  getState: () => invoke<MediaState>('get_media_state'),
  sendCommand: (command: SmtcCommand) => {
    void invoke('send_smtc_command', { command });
  },
  onStateChange: (callback) => subscribeEvent<MediaState>('smtc:state', callback),

  getBridgeStatus: () => invoke<BridgeStatus>('get_bridge_status'),
  onBridgeStatusChange: (callback) => subscribeEvent<BridgeStatus>('bridge:status', callback),
  restartBridge: () => {
    void invoke('restart_bridge');
  },

  getLyricsState: () => invoke<LyricsState>('get_lyrics_state'),
  onLyricsStateChange: (callback) => subscribeEvent<LyricsState>('lyrics:state', callback),
  adjustLyricsOffset: (deltaMs: number) => invoke<LyricsState>('adjust_lyrics_offset', { deltaMs }),
  resetLyricsOffset: () => invoke<LyricsState>('reset_lyrics_offset'),
  searchLyrics: (query: string) => invoke<LrcLibRecord[]>('search_lyrics', { query }),
  selectManualLyric: (record: LrcLibRecord) =>
    invoke<LyricsState>('select_manual_lyric', { record }),

  getOverlayMode: () => invoke<OverlayModeState>('get_overlay_mode'),
  onOverlayModeChange: (callback) => subscribeEvent<OverlayModeState>('overlay:mode', callback),
  setInteractiveHover: (inside: boolean) => {
    void invoke('set_interactive_hover', { inside });
  },
  setOverlayHover: (inside: boolean) => {
    void invoke('set_overlay_hover', { inside });
  },
  setInteractiveRects: (rects: InteractiveRect[]) => {
    void invoke('set_interactive_rects', { rects });
  },
  onCursorEnter: (callback) => subscribeEvent<void>('overlay:cursor-enter', () => callback()),
  onCursorLeft: (callback) => subscribeEvent<void>('overlay:cursor-left', () => callback()),

  toggleEditMode: () => {
    void invoke('toggle_edit_mode');
  },
  toggleHardLock: () => {
    void invoke('toggle_hard_lock');
  },
  toggleOverlayVisibility: () => {
    void invoke('toggle_overlay_visibility');
  },
  toggleSettings: (open?: boolean) => {
    void invoke('toggle_settings', { open: open ?? null });
  },
  resetWindowPosition: () => {
    void invoke('reset_window_position');
  },

  getSettings: () => invoke<AppSettings>('get_settings'),
  updateSettings: (settings: AppSettings) => {
    void invoke('update_settings', { settings });
  },
  resetSettings: () => invoke<AppSettings>('reset_settings'),
  onSettingsChange: (callback) => subscribeEvent<AppSettings>('settings:changed', callback),
  getInstalledFonts: () => invoke<string[]>('get_installed_fonts'),

  startDrag: () => {
    void invoke('start_drag');
  },
  updateDrag: () => {
    void invoke('update_drag');
  },
  endDrag: () => {
    void invoke('end_drag');
  },

  startResize: (direction: ResizeDirection) => {
    void invoke('start_resize', { direction });
  },
  updateResize: () => {
    void invoke('update_resize');
  },
  endResize: () => {
    void invoke('end_resize');
  },

  closeWindow: () => {
    void invoke('close_app');
  },
};

window.smtcApi = api;
