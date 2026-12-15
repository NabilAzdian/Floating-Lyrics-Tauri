import type { AppSettings, ColorAlpha } from '../types/smtc';

export const DEFAULT_APP_SETTINGS: AppSettings = {
  typography: {
    fontFamily: 'Segoe UI',
    activeFontSize: 17,
    passiveFontSize: 13,
    fontWeight: '600',
    lineHeight: 1.4,
    letterSpacing: 0,
    textAlign: 'center',
    visibleLines: 5,
  },
  appearance: {
    activeTextColor: { color: '#ffffff', alpha: 1 },
    upcomingTextColor: { color: '#e4e4e7', alpha: 0.72 },
    passedTextColor: { color: '#a1a1aa', alpha: 0.48 },
    progressAccentColor: { color: '#ffffff', alpha: 0.95 },
    textShadowIntensity: 85,
    textStrokeEnabled: false,
    textStrokeWidth: 1,
    activeGlowEnabled: true,
    backgroundColor: { color: '#09090b', alpha: 0 },
    borderRadius: 16,
    backdropBlur: 12,
  },
  layout: {
    showCoverArt: true,
    coverArtSize: 36,
    coverArtRadius: 8,
    showTrackInfo: true,
    showProgressBar: true,
    showSourceSelector: true,
    controlsVisibility: 'always',
    controlsPosition: 'bottom',
    visibleControls: {
      prev: true,
      playPause: true,
      next: true,
      offset: true,
      search: true,
      edit: true,
      lock: true,
      settings: true,
    },
    overlayWidth: 520,
    overlayHeight: 360,
    scale: 1,
  },
  general: {
    lyricTransition: 'scale',
    karaokeMode: 'auto',
    autoHideOnPause: false,
    autoHideWhenNoMedia: false,
    autoHideDelaySec: 10,
    launchOnStartup: false,
  },
  language: {
    autoRomaji: true,
    japaneseTopLine: 'kana',
    translateEnabled: false,
    translateTargetLang: 'id',
  },
};

export function toRgba(ca: ColorAlpha): string {
  const hex = ca.color.replace('#', '');
  const r = Number.parseInt(hex.slice(0, 2), 16) || 0;
  const g = Number.parseInt(hex.slice(2, 4), 16) || 0;
  const b = Number.parseInt(hex.slice(4, 6), 16) || 0;
  const a = Math.min(1, Math.max(0, ca.alpha));
  return `rgba(${r}, ${g}, ${b}, ${a})`;
}

export function buildGlowShadow(
  glowColor?: ColorAlpha,
  glowEnabled?: boolean
): string {
  if (!glowEnabled || !glowColor) return 'none';
  const innerGlow = toRgba({
    color: glowColor.color,
    alpha: Math.min(0.45, Math.max(0.25, glowColor.alpha * 0.42)),
  });
  const outerGlow = toRgba({
    color: glowColor.color,
    alpha: Math.min(0.24, Math.max(0.12, glowColor.alpha * 0.22)),
  });
  return `0 0 6px ${innerGlow}, 0 0 14px ${outerGlow}`;
}

export function buildTextShadow(
  intensity: number,
  glowColor?: ColorAlpha,
  glowEnabled?: boolean
): string {
  const parts: string[] = [];
  const k = Math.min(1, Math.max(0, intensity / 100));

  const glow = buildGlowShadow(glowColor, glowEnabled);
  if (glow !== 'none') {
    parts.push(glow);
  }

  if (k > 0) {
    parts.push(`0 1px 2px rgba(0, 0, 0, ${(0.95 * k).toFixed(2)})`);
    parts.push(`0 2px 6px rgba(0, 0, 0, ${(0.75 * k).toFixed(2)})`);
    parts.push(`0 3px 10px rgba(0, 0, 0, ${(0.45 * k).toFixed(2)})`);
  }

  return parts.length > 0 ? parts.join(', ') : 'none';
}
