import { useEffect, useMemo, useRef, useState } from 'react';
import type {
  AppSettings,
  ColorAlpha,
  ControlsPosition,
  ControlsVisibility,
  FontWeightOption,
  JapaneseTopLineOption,
  KaraokeMode,
  LyricTransitionStyle,
  TextAlignOption,
  TranslateTargetLang,
  VisibleControlsConfig,
  VisibleLinesCount,
} from '../types/smtc';
import { DEFAULT_APP_SETTINGS, toRgba } from '../utils/settings-defaults';

type SettingsTab = 'typography' | 'appearance' | 'layout' | 'language' | 'general';

const TABS: { id: SettingsTab; label: string }[] = [
  { id: 'typography', label: 'Tipografi' },
  { id: 'appearance', label: 'Warna & Efek' },
  { id: 'layout', label: 'Layout & Kontrol' },
  { id: 'language', label: 'Bahasa & Karaoke' },
  { id: 'general', label: 'Umum & Animasi' },
];

function ColorAlphaRow({
  label,
  value,
  onChange,
}: {
  label: string;
  value: ColorAlpha;
  onChange: (next: ColorAlpha) => void;
}) {
  const alphaPercent = Math.round(value.alpha * 100);
  return (
    <div className="flex flex-col gap-2 rounded-xl border border-white/8 bg-white/[0.03] p-3">
      <div className="flex items-center justify-between gap-3">
        <span className="text-xs font-medium text-zinc-200">{label}</span>
        <div className="flex items-center gap-2">
          <span
            className="h-4 w-4 rounded border border-white/20"
            style={{ backgroundColor: toRgba(value) }}
          />
          <input
            type="color"
            value={value.color}
            onChange={(e) => onChange({ ...value, color: e.target.value })}
            className="h-6 w-8 cursor-pointer rounded border border-white/15 bg-transparent p-0"
          />
          <span className="w-16 font-mono text-[11px] uppercase text-zinc-400">{value.color}</span>
        </div>
      </div>
      <div className="flex items-center gap-3">
        <span className="w-14 text-[11px] text-zinc-400">Opacity</span>
        <input
          type="range"
          min={0}
          max={100}
          step={1}
          value={alphaPercent}
          onChange={(e) => onChange({ ...value, alpha: Number(e.target.value) / 100 })}
          className="h-1.5 flex-1 cursor-pointer accent-emerald-400"
        />
        <span className="w-10 text-right font-mono text-[11px] tabular-nums text-zinc-300">
          {alphaPercent}%
        </span>
      </div>
    </div>
  );
}

function SliderRow({
  label,
  value,
  min,
  max,
  step = 1,
  unit = '',
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  onChange: (next: number) => void;
}) {
  return (
    <div className="flex items-center gap-3 rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5">
      <span className="min-w-[150px] text-xs font-medium text-zinc-200">{label}</span>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        className="h-1.5 flex-1 cursor-pointer accent-emerald-400"
      />
      <span className="w-16 text-right font-mono text-[11px] tabular-nums text-zinc-300">
        {value}
        {unit}
      </span>
    </div>
  );
}

function ToggleRow({
  label,
  description,
  checked,
  onChange,
}: {
  label: string;
  description?: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <label className="flex cursor-pointer items-center justify-between gap-3 rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5 transition hover:bg-white/[0.05]">
      <div className="min-w-0">
        <div className="text-xs font-medium text-zinc-200">{label}</div>
        {description && <div className="mt-0.5 text-[11px] text-zinc-400">{description}</div>}
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        onClick={() => onChange(!checked)}
        className={`relative h-5 w-9 shrink-0 rounded-full transition-colors ${
          checked ? 'bg-emerald-500' : 'bg-zinc-700'
        }`}
      >
        <span
          className={`absolute top-0.5 left-0.5 h-4 w-4 rounded-full bg-white shadow transition-transform ${
            checked ? 'translate-x-4' : 'translate-x-0'
          }`}
        />
      </button>
    </label>
  );
}

export function SettingsWindow() {
  const [tab, setTab] = useState<SettingsTab>('typography');
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_APP_SETTINGS);
  const [fonts, setFonts] = useState<string[]>(['Segoe UI']);
  const [fontsLoading, setFontsLoading] = useState(true);
  const [fontDropdownOpen, setFontDropdownOpen] = useState(false);
  const [fontSearch, setFontSearch] = useState('');
  const [confirmReset, setConfirmReset] = useState(false);

  const fontPickerRef = useRef<HTMLDivElement | null>(null);
  const settingsRef = useRef<AppSettings>(DEFAULT_APP_SETTINGS);

  useEffect(() => {
    let active = true;

    void window.smtcApi.getSettings().then((initial) => {
      if (active && initial) {
        settingsRef.current = initial;
        setSettings(initial);
      }
    });

    void window.smtcApi
      .getInstalledFonts()
      .then((list) => {
        if (active && Array.isArray(list) && list.length > 0) {
          setFonts(list);
        }
      })
      .finally(() => {
        if (active) setFontsLoading(false);
      });

    const unsub = window.smtcApi.onSettingsChange((next) => {
      settingsRef.current = next;
      setSettings(next);
    });

    return () => {
      active = false;
      unsub();
    };
  }, []);

  useEffect(() => {
    const handleOutsideClick = (e: MouseEvent) => {
      if (fontPickerRef.current && !fontPickerRef.current.contains(e.target as Node)) {
        setFontDropdownOpen(false);
      }
    };
    window.addEventListener('mousedown', handleOutsideClick);
    return () => window.removeEventListener('mousedown', handleOutsideClick);
  }, []);

  const filteredFonts = useMemo(() => {
    const q = fontSearch.trim().toLowerCase();
    if (!q) return fonts;
    return fonts.filter((f) => f.toLowerCase().includes(q));
  }, [fonts, fontSearch]);

  const commitSettings = (updater: (prev: AppSettings) => AppSettings) => {
    const next = updater(settingsRef.current);
    settingsRef.current = next;
    setSettings(next);
    window.smtcApi.updateSettings(next);
  };

  const handleConfirmReset = () => {
    void window.smtcApi.resetSettings().then((reset) => {
      settingsRef.current = reset;
      setSettings(reset);
      setConfirmReset(false);
    });
  };

  const controlItems: { key: keyof VisibleControlsConfig; label: string }[] = [
    { key: 'prev', label: 'Prev' },
    { key: 'playPause', label: 'Play / Pause' },
    { key: 'next', label: 'Next' },
    { key: 'offset', label: 'Offset (-250/+250ms)' },
    { key: 'search', label: 'Search' },
    { key: 'edit', label: 'Edit Mode' },
    { key: 'lock', label: 'Hard Lock' },
    { key: 'settings', label: 'Settings' },
  ];

  return (
    <div className="flex h-full w-full flex-col bg-zinc-950 text-zinc-100 select-none">
      {/* Header */}
      <div className="flex items-center justify-between border-b border-white/10 bg-zinc-900/60 px-5 py-3.5">
        <div>
          <h1 className="text-sm font-semibold tracking-tight text-white">
            Floating Lyrics — Settings
          </h1>
          <p className="text-[11px] text-zinc-400">
            Perubahan diterapkan real-time ke overlay dan tersimpan otomatis
          </p>
        </div>

        <div className="flex items-center gap-2">
          {confirmReset ? (
            <div className="flex items-center gap-1.5 rounded-lg border border-rose-500/30 bg-rose-500/10 px-2.5 py-1">
              <span className="text-[11px] text-rose-200">Reset semua pengaturan?</span>
              <button
                type="button"
                onClick={handleConfirmReset}
                className="rounded bg-rose-500 px-2 py-0.5 text-[11px] font-semibold text-white transition hover:bg-rose-400"
              >
                Ya, Reset
              </button>
              <button
                type="button"
                onClick={() => setConfirmReset(false)}
                className="rounded bg-white/10 px-2 py-0.5 text-[11px] text-zinc-300 transition hover:bg-white/20"
              >
                Batal
              </button>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setConfirmReset(true)}
              className="rounded-lg border border-white/15 bg-white/5 px-3 py-1.5 text-xs font-medium text-zinc-200 transition hover:bg-white/10"
            >
              Reset to Default
            </button>
          )}

          <button
            type="button"
            onClick={() => window.smtcApi.closeWindow()}
            title="Keluar dari Floating Lyrics"
            className="rounded-lg border border-rose-500/30 bg-rose-500/15 px-3 py-1.5 text-xs font-medium text-rose-200 transition hover:bg-rose-500/30"
          >
            Keluar
          </button>
        </div>
      </div>

      {/* Category Tabs */}
      <div className="flex gap-1 border-b border-white/10 bg-zinc-900/30 px-5 pt-2.5">
        {TABS.map((item) => {
          const active = tab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => setTab(item.id)}
              className={`rounded-t-lg px-3.5 py-2 text-xs font-medium transition ${
                active
                  ? 'border-b-2 border-emerald-400 bg-white/[0.06] text-white'
                  : 'text-zinc-400 hover:bg-white/[0.03] hover:text-zinc-200'
              }`}
            >
              {item.label}
            </button>
          );
        })}
      </div>

      {/* Tab Content */}
      <div className="lyrics-scroll min-h-0 flex-1 overflow-y-auto p-5">
        {tab === 'typography' && (
          <div className="flex flex-col gap-3">
            {/* Searchable Local Font Dropdown */}
            <div ref={fontPickerRef} className="relative flex flex-col gap-1.5 rounded-xl border border-white/8 bg-white/[0.03] p-3">
              <div className="flex items-center justify-between">
                <span className="text-xs font-medium text-zinc-200">Font Lokal Windows</span>
                <span className="text-[11px] text-zinc-400">
                  {fontsLoading ? 'Memuat font...' : `${fonts.length} font terdeteksi`}
                </span>
              </div>

              <button
                type="button"
                onClick={() => setFontDropdownOpen((prev) => !prev)}
                className="flex w-full items-center justify-between rounded-lg border border-white/15 bg-zinc-900 px-3 py-2 text-left text-xs text-white transition hover:border-white/30"
              >
                <span style={{ fontFamily: settings.typography.fontFamily }}>
                  {settings.typography.fontFamily}
                </span>
                <span className="text-[10px] text-zinc-400">{fontDropdownOpen ? '▲' : '▼'}</span>
              </button>

              {fontDropdownOpen && (
                <div className="absolute top-[74px] right-3 left-3 z-30 flex flex-col rounded-xl border border-white/15 bg-zinc-900 p-2 shadow-2xl">
                  <input
                    type="text"
                    value={fontSearch}
                    onChange={(e) => setFontSearch(e.target.value)}
                    placeholder="Cari font terinstal..."
                    autoFocus
                    className="mb-2 rounded-lg border border-white/15 bg-zinc-950 px-2.5 py-1.5 text-xs text-white placeholder-zinc-500 outline-none focus:border-emerald-400/60"
                  />
                  <div className="lyrics-scroll max-h-52 overflow-y-auto">
                    {filteredFonts.length === 0 ? (
                      <div className="py-4 text-center text-xs text-zinc-500">
                        Font tidak ditemukan
                      </div>
                    ) : (
                      filteredFonts.map((font) => {
                        const selected = font === settings.typography.fontFamily;
                        return (
                          <button
                            key={font}
                            type="button"
                            onClick={() => {
                              commitSettings((prev) => ({
                                ...prev,
                                typography: { ...prev.typography, fontFamily: font },
                              }));
                              setFontDropdownOpen(false);
                            }}
                            style={{ fontFamily: font }}
                            className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-xs transition ${
                              selected
                                ? 'bg-emerald-500/20 text-emerald-200'
                                : 'text-zinc-200 hover:bg-white/10'
                            }`}
                          >
                            <span className="truncate">{font}</span>
                            {selected && <span className="text-[10px]">✓</span>}
                          </button>
                        );
                      })
                    )}
                  </div>
                </div>
              )}
            </div>

            <SliderRow
              label="Ukuran Font Baris Aktif"
              value={settings.typography.activeFontSize}
              min={12}
              max={48}
              unit="px"
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  typography: { ...prev.typography, activeFontSize: val },
                }))
              }
            />

            <SliderRow
              label="Ukuran Font Baris Pasif"
              value={settings.typography.passiveFontSize}
              min={10}
              max={36}
              unit="px"
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  typography: { ...prev.typography, passiveFontSize: val },
                }))
              }
            />

            <div className="flex items-center justify-between gap-3 rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5">
              <span className="text-xs font-medium text-zinc-200">Font Weight</span>
              <div className="flex gap-1">
                {(['400', '500', '600', '700', '800'] as FontWeightOption[]).map((w) => (
                  <button
                    key={w}
                    type="button"
                    onClick={() =>
                      commitSettings((prev) => ({
                        ...prev,
                        typography: { ...prev.typography, fontWeight: w },
                      }))
                    }
                    className={`rounded-md px-2.5 py-1 font-mono text-[11px] transition ${
                      settings.typography.fontWeight === w
                        ? 'bg-emerald-500 text-zinc-950 font-semibold'
                        : 'bg-white/8 text-zinc-300 hover:bg-white/15'
                    }`}
                  >
                    {w}
                  </button>
                ))}
              </div>
            </div>

            <SliderRow
              label="Line Height"
              value={settings.typography.lineHeight}
              min={1.05}
              max={2.4}
              step={0.05}
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  typography: { ...prev.typography, lineHeight: val },
                }))
              }
            />

            <SliderRow
              label="Letter Spacing"
              value={settings.typography.letterSpacing}
              min={-1.5}
              max={8}
              step={0.25}
              unit="px"
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  typography: { ...prev.typography, letterSpacing: val },
                }))
              }
            />

            <div className="flex items-center justify-between gap-3 rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5">
              <span className="text-xs font-medium text-zinc-200">Perataan Teks</span>
              <div className="flex gap-1">
                {(
                  [
                    { id: 'left', label: 'Kiri' },
                    { id: 'center', label: 'Tengah' },
                    { id: 'right', label: 'Kanan' },
                  ] as { id: TextAlignOption; label: string }[]
                ).map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() =>
                      commitSettings((prev) => ({
                        ...prev,
                        typography: { ...prev.typography, textAlign: opt.id },
                      }))
                    }
                    className={`rounded-md px-3 py-1 text-xs transition ${
                      settings.typography.textAlign === opt.id
                        ? 'bg-emerald-500 font-semibold text-zinc-950'
                        : 'bg-white/8 text-zinc-300 hover:bg-white/15'
                    }`}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="flex items-center justify-between gap-3 rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5">
              <span className="text-xs font-medium text-zinc-200">Jumlah Baris Lirik Tampil</span>
              <div className="flex gap-1">
                {([1, 3, 5, 7] as VisibleLinesCount[]).map((count) => (
                  <button
                    key={count}
                    type="button"
                    onClick={() =>
                      commitSettings((prev) => ({
                        ...prev,
                        typography: { ...prev.typography, visibleLines: count },
                      }))
                    }
                    className={`w-9 rounded-md py-1 font-mono text-xs transition ${
                      settings.typography.visibleLines === count
                        ? 'bg-emerald-500 font-semibold text-zinc-950'
                        : 'bg-white/8 text-zinc-300 hover:bg-white/15'
                    }`}
                  >
                    {count}
                  </button>
                ))}
              </div>
            </div>
          </div>
        )}

        {tab === 'appearance' && (
          <div className="flex flex-col gap-3">
            <ColorAlphaRow
              label="Warna Teks Aktif"
              value={settings.appearance.activeTextColor}
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  appearance: { ...prev.appearance, activeTextColor: val },
                }))
              }
            />

            <ColorAlphaRow
              label="Warna Teks Belum Lewat (Upcoming)"
              value={settings.appearance.upcomingTextColor}
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  appearance: { ...prev.appearance, upcomingTextColor: val },
                }))
              }
            />

            <ColorAlphaRow
              label="Warna Teks Sudah Lewat (Passed)"
              value={settings.appearance.passedTextColor}
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  appearance: { ...prev.appearance, passedTextColor: val },
                }))
              }
            />

            <ColorAlphaRow
              label="Warna Aksen Progress Bar"
              value={settings.appearance.progressAccentColor}
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  appearance: { ...prev.appearance, progressAccentColor: val },
                }))
              }
            />

            <SliderRow
              label="Intensitas Text Shadow"
              value={settings.appearance.textShadowIntensity}
              min={0}
              max={100}
              unit="%"
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  appearance: { ...prev.appearance, textShadowIntensity: val },
                }))
              }
            />

            <ToggleRow
              label="Text Stroke / Outline"
              description="Garis tepi tipis pada teks agar kontras di background sangat terang"
              checked={settings.appearance.textStrokeEnabled}
              onChange={(checked) =>
                commitSettings((prev) => ({
                  ...prev,
                  appearance: { ...prev.appearance, textStrokeEnabled: checked },
                }))
              }
            />

            {settings.appearance.textStrokeEnabled && (
              <SliderRow
                label="Ketebalan Text Stroke"
                value={settings.appearance.textStrokeWidth}
                min={0.5}
                max={3}
                step={0.25}
                unit="px"
                onChange={(val) =>
                  commitSettings((prev) => ({
                    ...prev,
                    appearance: { ...prev.appearance, textStrokeWidth: val },
                  }))
                }
              />
            )}

            <ToggleRow
              label="Efek Glow Baris Aktif"
              description="Cahaya lembut di sekitar baris lirik yang sedang dinyanyikan"
              checked={settings.appearance.activeGlowEnabled}
              onChange={(checked) =>
                commitSettings((prev) => ({
                  ...prev,
                  appearance: { ...prev.appearance, activeGlowEnabled: checked },
                }))
              }
            />

            <ColorAlphaRow
              label="Warna Latar Belakang (0% = Transparan Penuh)"
              value={settings.appearance.backgroundColor}
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  appearance: { ...prev.appearance, backgroundColor: val },
                }))
              }
            />

            <SliderRow
              label="Border Radius"
              value={settings.appearance.borderRadius}
              min={0}
              max={32}
              unit="px"
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  appearance: { ...prev.appearance, borderRadius: val },
                }))
              }
            />

            {settings.appearance.backgroundColor.alpha > 0 && (
              <SliderRow
                label="Backdrop Blur"
                value={settings.appearance.backdropBlur}
                min={0}
                max={32}
                unit="px"
                onChange={(val) =>
                  commitSettings((prev) => ({
                    ...prev,
                    appearance: { ...prev.appearance, backdropBlur: val },
                  }))
                }
              />
            )}
          </div>
        )}

        {tab === 'layout' && (
          <div className="flex flex-col gap-3">
            <ToggleRow
              label="Tampilkan Cover Art"
              checked={settings.layout.showCoverArt}
              onChange={(checked) =>
                commitSettings((prev) => ({
                  ...prev,
                  layout: { ...prev.layout, showCoverArt: checked },
                }))
              }
            />

            {settings.layout.showCoverArt && (
              <>
                <SliderRow
                  label="Ukuran Cover Art"
                  value={settings.layout.coverArtSize}
                  min={24}
                  max={72}
                  unit="px"
                  onChange={(val) =>
                    commitSettings((prev) => ({
                      ...prev,
                      layout: { ...prev.layout, coverArtSize: val },
                    }))
                  }
                />
                <SliderRow
                  label="Rounded Cover Art"
                  value={settings.layout.coverArtRadius}
                  min={0}
                  max={36}
                  unit="px"
                  onChange={(val) =>
                    commitSettings((prev) => ({
                      ...prev,
                      layout: { ...prev.layout, coverArtRadius: val },
                    }))
                  }
                />
              </>
            )}

            <ToggleRow
              label="Tampilkan Judul & Artis"
              checked={settings.layout.showTrackInfo}
              onChange={(checked) =>
                commitSettings((prev) => ({
                  ...prev,
                  layout: { ...prev.layout, showTrackInfo: checked },
                }))
              }
            />

            <ToggleRow
              label="Tampilkan Progress Bar"
              checked={settings.layout.showProgressBar}
              onChange={(checked) =>
                commitSettings((prev) => ({
                  ...prev,
                  layout: { ...prev.layout, showProgressBar: checked },
                }))
              }
            />

            <ToggleRow
              label="Tampilkan Badge / Pemilih Sumber Audio"
              checked={settings.layout.showSourceSelector}
              onChange={(checked) =>
                commitSettings((prev) => ({
                  ...prev,
                  layout: { ...prev.layout, showSourceSelector: checked },
                }))
              }
            />

            <div className="flex items-center justify-between gap-3 rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5">
              <span className="text-xs font-medium text-zinc-200">
                Visibilitas Panel Kontrol &amp; Media
              </span>
              <div className="flex gap-1">
                {(
                  [
                    { id: 'always', label: 'Always Visible' },
                    { id: 'hover', label: 'Hover Only (Auto-Hide)' },
                  ] as { id: ControlsVisibility; label: string }[]
                ).map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() =>
                      commitSettings((prev) => ({
                        ...prev,
                        layout: { ...prev.layout, controlsVisibility: opt.id },
                      }))
                    }
                    className={`rounded-md px-2.5 py-1 text-xs transition ${
                      settings.layout.controlsVisibility === opt.id
                        ? 'bg-emerald-500 font-semibold text-zinc-950'
                        : 'bg-white/8 text-zinc-300 hover:bg-white/15'
                    }`}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="flex items-center justify-between gap-3 rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5">
              <span className="text-xs font-medium text-zinc-200">Posisi Panel Kontrol</span>
              <div className="flex gap-1">
                {(
                  [
                    { id: 'top', label: 'Di Atas Lirik' },
                    { id: 'bottom', label: 'Di Bawah Lirik' },
                  ] as { id: ControlsPosition; label: string }[]
                ).map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() =>
                      commitSettings((prev) => ({
                        ...prev,
                        layout: { ...prev.layout, controlsPosition: opt.id },
                      }))
                    }
                    className={`rounded-md px-2.5 py-1 text-xs transition ${
                      settings.layout.controlsPosition === opt.id
                        ? 'bg-emerald-500 font-semibold text-zinc-950'
                        : 'bg-white/8 text-zinc-300 hover:bg-white/15'
                    }`}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="rounded-xl border border-white/8 bg-white/[0.03] p-3">
              <div className="mb-2 text-xs font-medium text-zinc-200">
                Tombol Kontrol yang Ditampilkan
              </div>
              <div className="grid grid-cols-2 gap-1.5">
                {controlItems.map((item) => {
                  const active = settings.layout.visibleControls[item.key];
                  return (
                    <label
                      key={item.key}
                      className="flex cursor-pointer items-center gap-2 rounded-lg bg-white/[0.03] px-2.5 py-1.5 text-xs text-zinc-300 hover:bg-white/[0.07]"
                    >
                      <input
                        type="checkbox"
                        checked={active}
                        onChange={(e) =>
                          commitSettings((prev) => ({
                            ...prev,
                            layout: {
                              ...prev.layout,
                              visibleControls: {
                                ...prev.layout.visibleControls,
                                [item.key]: e.target.checked,
                              },
                            },
                          }))
                        }
                        className="h-3.5 w-3.5 accent-emerald-400"
                      />
                      <span>{item.label}</span>
                    </label>
                  );
                })}
              </div>
            </div>

            <SliderRow
              label="Lebar Kotak Overlay"
              value={settings.layout.overlayWidth}
              min={280}
              max={1200}
              step={4}
              unit="px"
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  layout: { ...prev.layout, overlayWidth: val },
                }))
              }
            />

            <SliderRow
              label="Tinggi Kotak Overlay"
              value={settings.layout.overlayHeight}
              min={140}
              max={800}
              step={4}
              unit="px"
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  layout: { ...prev.layout, overlayHeight: val },
                }))
              }
            />

            <SliderRow
              label="Skala Keseluruhan"
              value={settings.layout.scale}
              min={0.7}
              max={1.5}
              step={0.05}
              unit="x"
              onChange={(val) =>
                commitSettings((prev) => ({
                  ...prev,
                  layout: { ...prev.layout, scale: val },
                }))
              }
            />
          </div>
        )}

        {tab === 'language' && (
          <div className="flex flex-col gap-3">
            <div className="flex flex-col gap-2 rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5">
              <div className="flex items-center justify-between gap-3">
                <div>
                  <div className="text-xs font-medium text-zinc-200">Mode Highlight Lirik</div>
                  <div className="mt-0.5 text-[11px] text-zinc-400">
                    Otomatis mengutamakan waktu asli per kata. Jika hanya ada waktu per baris, aplikasi memperkirakan waktu tiap kata.
                  </div>
                </div>
                <div className="flex shrink-0 gap-1">
                  {(
                    [
                      { id: 'auto', label: 'Otomatis' },
                      { id: 'real', label: 'Hanya Waktu Asli' },
                      { id: 'off', label: 'Per Baris' },
                    ] as { id: KaraokeMode; label: string }[]
                  ).map((opt) => (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() =>
                        commitSettings((prev) => ({
                          ...prev,
                          general: { ...prev.general, karaokeMode: opt.id },
                        }))
                      }
                      className={`rounded-md px-2.5 py-1 text-xs transition ${
                        settings.general.karaokeMode === opt.id
                          ? 'bg-emerald-500 font-semibold text-zinc-950'
                          : 'bg-white/8 text-zinc-300 hover:bg-white/15'
                      }`}
                    >
                      {opt.label}
                    </button>
                  ))}
                </div>
              </div>
            </div>

            <ToggleRow
              label="Auto-Romaji Lirik Jepang"
              description="Analisis morfologi offline (kuromoji): mengonversi lirik Jepang ke Romaji akurat"
              checked={settings.language.autoRomaji}
              onChange={(checked) =>
                commitSettings((prev) => ({
                  ...prev,
                  language: { ...prev.language, autoRomaji: checked },
                }))
              }
            />

            {settings.language.autoRomaji && (
              <div className="flex items-center justify-between gap-3 rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5">
                <span className="text-xs font-medium text-zinc-200">Baris Atas Lirik Jepang</span>
                <div className="flex flex-wrap justify-end gap-1">
                  {(
                    [
                      { id: 'kana', label: 'Hiragana / Katakana' },
                      { id: 'original', label: 'Asli (Kanji/Kana)' },
                      { id: 'none', label: 'Nonaktif (Romaji Saja)' },
                    ] as { id: JapaneseTopLineOption; label: string }[]
                  ).map((opt) => (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() =>
                        commitSettings((prev) => ({
                          ...prev,
                          language: { ...prev.language, japaneseTopLine: opt.id },
                        }))
                      }
                      className={`rounded-md px-2.5 py-1 text-xs transition ${
                        settings.language.japaneseTopLine === opt.id
                          ? 'bg-emerald-500 font-semibold text-zinc-950'
                          : 'bg-white/8 text-zinc-300 hover:bg-white/15'
                      }`}
                    >
                      {opt.label}
                    </button>
                  ))}
                </div>
              </div>
            )}

            <ToggleRow
              label="Terjemahan Lirik (Translate)"
              description="Menampilkan terjemahan baris demi baris di bawah lirik"
              checked={settings.language.translateEnabled}
              onChange={(checked) =>
                commitSettings((prev) => ({
                  ...prev,
                  language: { ...prev.language, translateEnabled: checked },
                }))
              }
            />

            {settings.language.translateEnabled && (
              <div className="flex items-center justify-between gap-3 rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5">
                <span className="text-xs font-medium text-zinc-200">Bahasa Terjemahan</span>
                <div className="flex flex-wrap justify-end gap-1">
                  {(
                    [
                      { id: 'id', label: 'Indonesia' },
                      { id: 'en', label: 'English' },
                      { id: 'ms', label: 'Melayu' },
                      { id: 'ja', label: '日本語' },
                      { id: 'ko', label: '한국어' },
                    ] as { id: TranslateTargetLang; label: string }[]
                  ).map((opt) => (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() =>
                        commitSettings((prev) => ({
                          ...prev,
                          language: { ...prev.language, translateTargetLang: opt.id },
                        }))
                      }
                      className={`rounded-md px-2.5 py-1 text-xs transition ${
                        settings.language.translateTargetLang === opt.id
                          ? 'bg-emerald-500 font-semibold text-zinc-950'
                          : 'bg-white/8 text-zinc-300 hover:bg-white/15'
                      }`}
                    >
                      {opt.label}
                    </button>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}

        {tab === 'general' && (
          <div className="flex flex-col gap-3">
            <div className="flex items-center justify-between gap-3 rounded-xl border border-white/8 bg-white/[0.03] px-3 py-2.5">
              <span className="text-xs font-medium text-zinc-200">Gaya Transisi Lirik</span>
              <div className="flex gap-1">
                {(
                  [
                    { id: 'fade', label: 'Smooth Fade' },
                    { id: 'slide', label: 'Slide' },
                    { id: 'scale', label: 'Subtle Scale' },
                    { id: 'none', label: 'Off' },
                  ] as { id: LyricTransitionStyle; label: string }[]
                ).map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() =>
                      commitSettings((prev) => ({
                        ...prev,
                        general: { ...prev.general, lyricTransition: opt.id },
                      }))
                    }
                    className={`rounded-md px-2.5 py-1 text-xs transition ${
                      settings.general.lyricTransition === opt.id
                        ? 'bg-emerald-500 font-semibold text-zinc-950'
                        : 'bg-white/8 text-zinc-300 hover:bg-white/15'
                    }`}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>

            <ToggleRow
              label="Sembunyikan Overlay Otomatis Saat Paused"
              description="Menyembunyikan overlay secara halus jika media dijeda melewati batas waktu"
              checked={settings.general.autoHideOnPause}
              onChange={(checked) =>
                commitSettings((prev) => ({
                  ...prev,
                  general: { ...prev.general, autoHideOnPause: checked },
                }))
              }
            />

            {settings.general.autoHideOnPause && (
              <SliderRow
                label="Tunggu Sebelum Sembunyi"
                value={settings.general.autoHideDelaySec}
                min={1}
                max={120}
                unit=" dtk"
                onChange={(val) =>
                  commitSettings((prev) => ({
                    ...prev,
                    general: { ...prev.general, autoHideDelaySec: val },
                  }))
                }
              />
            )}

            <ToggleRow
              label="Sembunyikan Overlay Saat Tidak Ada Media"
              description="Sembunyikan overlay otomatis bila semua pemutar audio berhenti atau ditutup"
              checked={settings.general.autoHideWhenNoMedia}
              onChange={(checked) =>
                commitSettings((prev) => ({
                  ...prev,
                  general: { ...prev.general, autoHideWhenNoMedia: checked },
                }))
              }
            />

            <ToggleRow
              label="Launch on Startup"
              description="Jalankan Floating Lyrics otomatis saat Windows masuk (login)"
              checked={settings.general.launchOnStartup}
              onChange={(checked) =>
                commitSettings((prev) => ({
                  ...prev,
                  general: { ...prev.general, launchOnStartup: checked },
                }))
              }
            />

            <div className="rounded-xl border border-white/8 bg-white/[0.03] p-3">
              <div className="mb-2 text-xs font-medium text-zinc-200">Global Shortcut Aktif</div>
              <div className="flex flex-col gap-2 text-xs text-zinc-300">
                <div className="flex items-center justify-between rounded-lg bg-white/[0.04] px-3 py-2">
                  <span>Edit Mode (Drag & Resize)</span>
                  <kbd className="rounded border border-white/15 bg-zinc-900 px-2 py-0.5 font-mono text-[11px] text-emerald-300">
                    Ctrl + Shift + E
                  </kbd>
                </div>
                <div className="flex items-center justify-between rounded-lg bg-white/[0.04] px-3 py-2">
                  <span>Hard Lock (Tembus Klik Total)</span>
                  <kbd className="rounded border border-white/15 bg-zinc-900 px-2 py-0.5 font-mono text-[11px] text-emerald-300">
                    Ctrl + Shift + L
                  </kbd>
                </div>
                <div className="flex items-center justify-between rounded-lg bg-white/[0.04] px-3 py-2">
                  <span>Tampilkan / Sembunyikan Overlay</span>
                  <kbd className="rounded border border-white/15 bg-zinc-900 px-2 py-0.5 font-mono text-[11px] text-emerald-300">
                    Ctrl + Shift + H
                  </kbd>
                </div>
              </div>
              <div className="mt-3 flex gap-2">
                <button
                  type="button"
                  onClick={() => window.smtcApi.toggleEditMode()}
                  className="flex-1 rounded-lg border border-white/15 bg-white/8 py-1.5 text-xs font-medium text-white transition hover:bg-white/15"
                >
                  Toggle Edit Mode
                </button>
                <button
                  type="button"
                  onClick={() => window.smtcApi.resetWindowPosition()}
                  className="flex-1 rounded-lg border border-white/15 bg-white/8 py-1.5 text-xs font-medium text-white transition hover:bg-white/15"
                >
                  Reset Posisi Overlay
                </button>
              </div>
            </div>
          </div>
        )}
      </div>

      {/* Subtle Footer Watermark */}
      <div className="flex items-center justify-between border-t border-white/6 bg-zinc-950/90 px-5 py-2 text-[11px] text-zinc-500">
        <span>Floating Lyrics</span>
        <span>Made by Nabil Azdian / Kasumi Yuu • IG @mnabzfz</span>
      </div>
    </div>
  );
}
