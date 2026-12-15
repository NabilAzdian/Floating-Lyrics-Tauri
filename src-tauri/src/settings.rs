use crate::types::WindowBounds;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::{LogicalSize, PhysicalPosition, WebviewWindow};

pub const DEFAULT_WINDOW_WIDTH: u32 = 520;
pub const DEFAULT_WINDOW_HEIGHT: u32 = 360;
pub const MIN_WINDOW_WIDTH: u32 = 280;
pub const MIN_WINDOW_HEIGHT: u32 = 140;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorAlpha {
    pub color: String,
    pub alpha: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisibleControlsConfig {
    pub prev: bool,
    pub play_pause: bool,
    pub next: bool,
    pub offset: bool,
    pub search: bool,
    pub edit: bool,
    pub lock: bool,
    pub settings: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypographySettings {
    pub font_family: String,
    pub active_font_size: u32,
    pub passive_font_size: u32,
    pub font_weight: String,
    pub line_height: f64,
    pub letter_spacing: f64,
    pub text_align: String,
    pub visible_lines: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceSettings {
    pub active_text_color: ColorAlpha,
    pub upcoming_text_color: ColorAlpha,
    pub passed_text_color: ColorAlpha,
    pub progress_accent_color: ColorAlpha,
    pub text_shadow_intensity: u32,
    pub text_stroke_enabled: bool,
    pub text_stroke_width: f64,
    pub active_glow_enabled: bool,
    pub background_color: ColorAlpha,
    pub border_radius: u32,
    pub backdrop_blur: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutSettings {
    pub show_cover_art: bool,
    pub cover_art_size: u32,
    pub cover_art_radius: u32,
    pub show_track_info: bool,
    pub show_progress_bar: bool,
    pub show_source_selector: bool,
    pub controls_visibility: String,
    pub controls_position: String,
    pub visible_controls: VisibleControlsConfig,
    pub overlay_width: u32,
    pub overlay_height: u32,
    pub scale: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralSettings {
    pub lyric_transition: String,
    pub karaoke_mode: String,
    pub auto_hide_on_pause: bool,
    pub auto_hide_when_no_media: bool,
    pub auto_hide_delay_sec: u32,
    pub launch_on_startup: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageSettings {
    pub auto_romaji: bool,
    pub japanese_top_line: String,
    pub translate_enabled: bool,
    pub translate_target_lang: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub typography: TypographySettings,
    pub appearance: AppearanceSettings,
    pub layout: LayoutSettings,
    pub general: GeneralSettings,
    pub language: LanguageSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            typography: TypographySettings {
                font_family: "Segoe UI".to_string(),
                active_font_size: 17,
                passive_font_size: 13,
                font_weight: "600".to_string(),
                line_height: 1.4,
                letter_spacing: 0.0,
                text_align: "center".to_string(),
                visible_lines: 5,
            },
            appearance: AppearanceSettings {
                active_text_color: ColorAlpha {
                    color: "#ffffff".to_string(),
                    alpha: 1.0,
                },
                upcoming_text_color: ColorAlpha {
                    color: "#e4e4e7".to_string(),
                    alpha: 0.72,
                },
                passed_text_color: ColorAlpha {
                    color: "#a1a1aa".to_string(),
                    alpha: 0.48,
                },
                progress_accent_color: ColorAlpha {
                    color: "#ffffff".to_string(),
                    alpha: 0.95,
                },
                text_shadow_intensity: 85,
                text_stroke_enabled: false,
                text_stroke_width: 1.0,
                active_glow_enabled: true,
                background_color: ColorAlpha {
                    color: "#09090b".to_string(),
                    alpha: 0.0,
                },
                border_radius: 16,
                backdrop_blur: 12,
            },
            layout: LayoutSettings {
                show_cover_art: true,
                cover_art_size: 36,
                cover_art_radius: 8,
                show_track_info: true,
                show_progress_bar: true,
                show_source_selector: true,
                controls_visibility: "always".to_string(),
                controls_position: "bottom".to_string(),
                visible_controls: VisibleControlsConfig {
                    prev: true,
                    play_pause: true,
                    next: true,
                    offset: true,
                    search: true,
                    edit: true,
                    lock: true,
                    settings: true,
                },
                overlay_width: DEFAULT_WINDOW_WIDTH,
                overlay_height: DEFAULT_WINDOW_HEIGHT,
                scale: 1.0,
            },
            general: GeneralSettings {
                lyric_transition: "scale".to_string(),
                karaoke_mode: "auto".to_string(),
                auto_hide_on_pause: false,
                auto_hide_when_no_media: false,
                auto_hide_delay_sec: 10,
                launch_on_startup: false,
            },
            language: LanguageSettings {
                auto_romaji: true,
                japanese_top_line: "kana".to_string(),
                translate_enabled: false,
                translate_target_lang: "id".to_string(),
            },
        }
    }
}

fn clamp_f64(val: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if !val.is_finite() {
        fallback
    } else {
        val.clamp(min, max)
    }
}

fn as_hex_color(val: &str, fallback: &str) -> String {
    let trimmed = val.trim();
    if trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        trimmed.to_ascii_lowercase()
    } else {
        fallback.to_string()
    }
}

fn as_enum<'a>(val: &str, allowed: &[&'a str], fallback: &'a str) -> String {
    if allowed.contains(&val) {
        val.to_string()
    } else {
        fallback.to_string()
    }
}

pub fn normalize_settings(mut s: AppSettings) -> AppSettings {
    let def = AppSettings::default();

    if s.typography.font_family.trim().is_empty() {
        s.typography.font_family = def.typography.font_family;
    } else {
        s.typography.font_family = s.typography.font_family.trim().to_string();
    }
    s.typography.active_font_size = s.typography.active_font_size.clamp(12, 48);
    s.typography.passive_font_size = s.typography.passive_font_size.clamp(10, 36);
    s.typography.font_weight = as_enum(
        &s.typography.font_weight,
        &["400", "500", "600", "700", "800"],
        &def.typography.font_weight,
    );
    s.typography.line_height =
        (clamp_f64(s.typography.line_height, 1.05, 2.4, def.typography.line_height) * 20.0).round()
            / 20.0;
    s.typography.letter_spacing =
        (clamp_f64(s.typography.letter_spacing, -1.5, 8.0, def.typography.letter_spacing) * 4.0)
            .round()
            / 4.0;
    s.typography.text_align = as_enum(
        &s.typography.text_align,
        &["left", "center", "right"],
        &def.typography.text_align,
    );
    if !matches!(s.typography.visible_lines, 1 | 3 | 5 | 7) {
        s.typography.visible_lines = def.typography.visible_lines;
    }

    s.appearance.active_text_color.color = as_hex_color(
        &s.appearance.active_text_color.color,
        &def.appearance.active_text_color.color,
    );
    s.appearance.active_text_color.alpha = (clamp_f64(
        s.appearance.active_text_color.alpha,
        0.0,
        1.0,
        def.appearance.active_text_color.alpha,
    ) * 100.0)
        .round()
        / 100.0;

    s.appearance.upcoming_text_color.color = as_hex_color(
        &s.appearance.upcoming_text_color.color,
        &def.appearance.upcoming_text_color.color,
    );
    s.appearance.upcoming_text_color.alpha = (clamp_f64(
        s.appearance.upcoming_text_color.alpha,
        0.0,
        1.0,
        def.appearance.upcoming_text_color.alpha,
    ) * 100.0)
        .round()
        / 100.0;

    s.appearance.passed_text_color.color = as_hex_color(
        &s.appearance.passed_text_color.color,
        &def.appearance.passed_text_color.color,
    );
    s.appearance.passed_text_color.alpha = (clamp_f64(
        s.appearance.passed_text_color.alpha,
        0.0,
        1.0,
        def.appearance.passed_text_color.alpha,
    ) * 100.0)
        .round()
        / 100.0;

    s.appearance.progress_accent_color.color = as_hex_color(
        &s.appearance.progress_accent_color.color,
        &def.appearance.progress_accent_color.color,
    );
    s.appearance.progress_accent_color.alpha = (clamp_f64(
        s.appearance.progress_accent_color.alpha,
        0.0,
        1.0,
        def.appearance.progress_accent_color.alpha,
    ) * 100.0)
        .round()
        / 100.0;

    s.appearance.text_shadow_intensity = s.appearance.text_shadow_intensity.min(100);
    s.appearance.text_stroke_width = (clamp_f64(
        s.appearance.text_stroke_width,
        0.5,
        3.0,
        def.appearance.text_stroke_width,
    ) * 4.0)
        .round()
        / 4.0;
    s.appearance.background_color.color = as_hex_color(
        &s.appearance.background_color.color,
        &def.appearance.background_color.color,
    );
    s.appearance.background_color.alpha = (clamp_f64(
        s.appearance.background_color.alpha,
        0.0,
        1.0,
        def.appearance.background_color.alpha,
    ) * 100.0)
        .round()
        / 100.0;
    s.appearance.border_radius = s.appearance.border_radius.min(32);
    s.appearance.backdrop_blur = s.appearance.backdrop_blur.min(32);

    s.layout.cover_art_size = s.layout.cover_art_size.clamp(24, 72);
    s.layout.cover_art_radius = s.layout.cover_art_radius.min(36);
    s.layout.controls_visibility = as_enum(
        &s.layout.controls_visibility,
        &["always", "hover"],
        &def.layout.controls_visibility,
    );
    s.layout.controls_position = as_enum(
        &s.layout.controls_position,
        &["top", "bottom"],
        &def.layout.controls_position,
    );
    s.layout.overlay_width = s.layout.overlay_width.clamp(MIN_WINDOW_WIDTH, 1400);
    s.layout.overlay_height = s.layout.overlay_height.clamp(MIN_WINDOW_HEIGHT, 900);
    s.layout.scale = (clamp_f64(s.layout.scale, 0.7, 1.5, def.layout.scale) * 20.0).round() / 20.0;

    s.general.lyric_transition = as_enum(
        &s.general.lyric_transition,
        &["fade", "slide", "scale", "none"],
        &def.general.lyric_transition,
    );
    let k_mode = if s.general.karaoke_mode == "always" {
        "auto"
    } else {
        s.general.karaoke_mode.as_str()
    };
    s.general.karaoke_mode = as_enum(k_mode, &["auto", "real", "off"], &def.general.karaoke_mode);
    s.general.auto_hide_delay_sec = s.general.auto_hide_delay_sec.clamp(1, 120);

    s.language.japanese_top_line = as_enum(
        &s.language.japanese_top_line,
        &["kana", "original", "none"],
        &def.language.japanese_top_line,
    );
    s.language.translate_target_lang = as_enum(
        &s.language.translate_target_lang,
        &["id", "en", "ms", "ja", "ko"],
        &def.language.translate_target_lang,
    );

    s
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct PersistedConfig {
    #[serde(default)]
    bounds: Option<WindowBounds>,
    #[serde(default)]
    settings: AppSettings,
}

pub struct ConfigStore {
    config_path: PathBuf,
    data: PersistedConfig,
}

impl ConfigStore {
    pub fn load(app_data_dir: PathBuf) -> Self {
        let config_path = app_data_dir.join("config.json");
        let mut data: PersistedConfig = fs::read_to_string(&config_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        data.settings = normalize_settings(data.settings);
        Self { config_path, data }
    }

    pub fn get_settings(&self) -> AppSettings {
        self.data.settings.clone()
    }

    pub fn update_settings(&mut self, next: AppSettings) -> AppSettings {
        self.data.settings = normalize_settings(next);
        self.save_to_disk();
        self.data.settings.clone()
    }

    pub fn reset_settings(&mut self) -> AppSettings {
        self.data.settings = AppSettings::default();
        self.save_to_disk();
        self.data.settings.clone()
    }

    pub fn save_bounds(&mut self, bounds: WindowBounds) {
        self.data.bounds = Some(bounds);
        self.data.settings.layout.overlay_width = bounds.width.clamp(MIN_WINDOW_WIDTH, 1400);
        self.data.settings.layout.overlay_height = bounds.height.clamp(MIN_WINDOW_HEIGHT, 900);
        self.save_to_disk();
    }

    pub fn get_initial_bounds(&self, window: &WebviewWindow) -> WindowBounds {
        let width = self.data.settings.layout.overlay_width.max(MIN_WINDOW_WIDTH);
        let height = self
            .data
            .settings
            .layout
            .overlay_height
            .max(MIN_WINDOW_HEIGHT);

        if let Some(saved) = self.data.bounds {
            if is_bounds_on_screen(window, saved) {
                return WindowBounds {
                    x: saved.x,
                    y: saved.y,
                    width,
                    height,
                };
            }
        }

        get_centered_primary_bounds(window, width, height)
    }

    fn save_to_disk(&self) {
        if let Some(parent) = self.config_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.data) {
            let _ = fs::write(&self.config_path, json);
        }
    }
}

pub fn get_centered_primary_bounds(window: &WebviewWindow, width: u32, height: u32) -> WindowBounds {
    if let Ok(Some(monitor)) = window.primary_monitor() {
        let pos = monitor.position();
        let size = monitor.size();
        let scale = monitor.scale_factor();
        let phys_w = (width as f64 * scale).round() as i32;
        let phys_h = (height as f64 * scale).round() as i32;
        let x = pos.x + ((size.width as i32 - phys_w) / 2);
        let y = pos.y + ((size.height as i32 - phys_h) / 2);
        return WindowBounds {
            x,
            y,
            width,
            height,
        };
    }

    WindowBounds {
        x: 200,
        y: 200,
        width,
        height,
    }
}

fn is_bounds_on_screen(window: &WebviewWindow, bounds: WindowBounds) -> bool {
    let Ok(monitors) = window.available_monitors() else {
        return true;
    };
    if monitors.is_empty() {
        return true;
    }

    let cx = bounds.x + (bounds.width as i32) / 2;
    let cy = bounds.y + (bounds.height as i32) / 2;

    monitors.into_iter().any(|m| {
        let pos = m.position();
        let size = m.size();
        cx >= pos.x
            && cx < pos.x + size.width as i32
            && cy >= pos.y
            && cy < pos.y + size.height as i32
    })
}

pub fn apply_window_bounds(window: &WebviewWindow, bounds: WindowBounds) {
    let _ = window.set_position(PhysicalPosition::new(bounds.x, bounds.y));
    let _ = window.set_size(LogicalSize::new(bounds.width as f64, bounds.height as f64));
}
