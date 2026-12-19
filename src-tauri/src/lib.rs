mod cursor_tracker;
mod fonts;
mod japanese;
mod kugou_krc;
mod lyrics_matcher;
mod lyrics_service;
mod memory;
mod netease_yrc;
mod settings;
mod smtc;
mod title_cleaner;
mod translation;
mod types;

use cursor_tracker::{
    apply_physical_bounds, compute_resize_bounds, get_cursor_pos, spawn_cursor_tracker,
    sync_ignore_cursor, CursorTrackerState, DragSession, InteractionKind, ResizeSession,
};
use fonts::get_installed_windows_fonts;
use lyrics_service::LyricsService;
use settings::{
    apply_window_bounds, get_centered_primary_bounds, AppSettings, ConfigStore,
    DEFAULT_WINDOW_HEIGHT, DEFAULT_WINDOW_WIDTH,
};
use smtc::SmtcController;
use std::sync::{Arc, Mutex};
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder,
};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use types::{
    BridgeStatus, InteractiveRect, LrcLibRecord, LyricsState, MediaState, OverlayModeState,
    ResizeDirection, SmtcCommand, WindowBounds,
};

struct TrayMenuHandles {
    edit_item: CheckMenuItem<tauri::Wry>,
    lock_item: CheckMenuItem<tauri::Wry>,
    visible_item: CheckMenuItem<tauri::Wry>,
}

pub struct AppState {
    config: Mutex<ConfigStore>,
    mode: Mutex<OverlayModeState>,
    tracker: Arc<Mutex<CursorTrackerState>>,
    smtc: SmtcController,
    lyrics: Arc<LyricsService>,
    tray_handles: Mutex<Option<TrayMenuHandles>>,
}

fn read_logical_bounds(win: &tauri::WebviewWindow) -> Option<WindowBounds> {
    let pos = win.outer_position().ok()?;
    let size = win.outer_size().ok()?;
    let scale = win.scale_factor().unwrap_or(1.0);
    Some(WindowBounds {
        x: pos.x,
        y: pos.y,
        width: ((size.width as f64) / scale).round().max(1.0) as u32,
        height: ((size.height as f64) / scale).round().max(1.0) as u32,
    })
}

fn read_physical_bounds(win: &tauri::WebviewWindow) -> Option<WindowBounds> {
    let pos = win.outer_position().ok()?;
    let size = win.outer_size().ok()?;
    Some(WindowBounds {
        x: pos.x,
        y: pos.y,
        width: size.width,
        height: size.height,
    })
}

fn broadcast_settings(app: &AppHandle, settings: &AppSettings) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.emit("settings:changed", settings);
    }
    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.emit("settings:changed", settings);
    }
}

fn sync_tray_checks(state: &AppState, mode: &OverlayModeState) {
    let handles = {
        let Ok(guard) = state.tray_handles.lock() else {
            return;
        };
        guard.as_ref().map(|h| {
            (
                h.edit_item.clone(),
                h.lock_item.clone(),
                h.visible_item.clone(),
            )
        })
    };
    if let Some((edit_item, lock_item, visible_item)) = handles {
        let _ = edit_item.set_checked(mode.edit_mode);
        let _ = lock_item.set_checked(mode.hard_locked);
        let _ = visible_item.set_checked(mode.overlay_visible);
    }
}

fn set_overlay_mode(
    app: &AppHandle,
    state: &AppState,
    edit_mode: Option<bool>,
    hard_locked: Option<bool>,
    settings_open: Option<bool>,
    overlay_visible: Option<bool>,
    toast: Option<&str>,
) -> OverlayModeState {
    let next = {
        let mut m = state.mode.lock().unwrap();
        if let Some(v) = edit_mode {
            m.edit_mode = v;
        }
        if let Some(v) = hard_locked {
            m.hard_locked = v;
        }
        if let Some(v) = settings_open {
            m.settings_open = v;
        }
        if let Some(v) = overlay_visible {
            m.overlay_visible = v;
        }
        if let Some(msg) = toast {
            m.toast_message = Some(msg.to_string());
            m.toast_nonce += 1;
        }
        m.clone()
    };

    if let Ok(mut tr) = state.tracker.lock() {
        tr.edit_mode = next.edit_mode;
        tr.hard_locked = next.hard_locked;
        tr.overlay_visible = next.overlay_visible;
    }
    sync_ignore_cursor(app, &state.tracker);

    if let Some(win) = app.get_webview_window("main") {
        let _ = win.emit("overlay:mode", &next);
    }
    sync_tray_checks(state, &next);
    next
}

fn do_toggle_edit_mode(app: &AppHandle, state: &AppState) -> OverlayModeState {
    let (currently_edit, was_locked) = {
        let m = state.mode.lock().unwrap();
        (m.edit_mode, m.hard_locked)
    };

    if !currently_edit {
        let toast = if was_locked {
            "Unlocked — Edit Mode aktif (Ctrl+Shift+E)"
        } else {
            "Edit Mode aktif"
        };
        return set_overlay_mode(app, state, Some(true), Some(false), None, None, Some(toast));
    }

    if let Ok(mut tr) = state.tracker.lock() {
        tr.active_interaction = None;
        tr.drag_session = None;
        tr.resize_session = None;
    }
    if let Some(win) = app.get_webview_window("main") {
        if let Some(bounds) = read_logical_bounds(&win) {
            let updated = {
                let mut cfg = state.config.lock().unwrap();
                cfg.save_bounds(bounds);
                cfg.get_settings()
            };
            broadcast_settings(app, &updated);
        }
    }

    set_overlay_mode(
        app,
        state,
        Some(false),
        None,
        None,
        None,
        Some("Edit Mode selesai"),
    )
}

fn do_toggle_hard_lock(app: &AppHandle, state: &AppState) -> OverlayModeState {
    let (currently_locked, was_edit) = {
        let m = state.mode.lock().unwrap();
        (m.hard_locked, m.edit_mode)
    };

    if !currently_locked {
        if let Ok(mut tr) = state.tracker.lock() {
            tr.active_interaction = None;
            tr.drag_session = None;
            tr.resize_session = None;
            tr.cursor_inside_overlay = false;
        }
        if was_edit {
            if let Some(win) = app.get_webview_window("main") {
                if let Some(bounds) = read_logical_bounds(&win) {
                    let updated = {
                        let mut cfg = state.config.lock().unwrap();
                        cfg.save_bounds(bounds);
                        cfg.get_settings()
                    };
                    broadcast_settings(app, &updated);
                }
            }
        }
        return set_overlay_mode(
            app,
            state,
            Some(false),
            Some(true),
            None,
            None,
            Some("Locked — tekan Ctrl+Shift+L untuk membuka"),
        );
    }

    set_overlay_mode(
        app,
        state,
        None,
        Some(false),
        None,
        None,
        Some("Unlocked — mode normal aktif"),
    )
}

fn do_toggle_visibility(app: &AppHandle, state: &AppState) -> OverlayModeState {
    let next_visible = !state.mode.lock().unwrap().overlay_visible;
    if let Some(win) = app.get_webview_window("main") {
        if next_visible {
            let _ = win.show();
        } else {
            if let Ok(mut tr) = state.tracker.lock() {
                tr.active_interaction = None;
                tr.drag_session = None;
                tr.resize_session = None;
                tr.cursor_inside_overlay = false;
            }
            let _ = win.hide();
        }
    }
    let toast = if next_visible {
        "Overlay ditampilkan"
    } else {
        "Overlay disembunyikan (Ctrl+Shift+H)"
    };
    set_overlay_mode(app, state, None, None, None, Some(next_visible), Some(toast))
}

fn do_reset_position(app: &AppHandle, state: &AppState) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let current = read_logical_bounds(&win);
    let w = current
        .map(|b| b.width)
        .filter(|&w| w > 0)
        .unwrap_or(DEFAULT_WINDOW_WIDTH);
    let h = current
        .map(|b| b.height)
        .filter(|&h| h > 0)
        .unwrap_or(DEFAULT_WINDOW_HEIGHT);
    let target = get_centered_primary_bounds(&win, w, h);
    let _ = win.set_position(tauri::PhysicalPosition::new(target.x, target.y));
    let _ = win.set_size(LogicalSize::new(target.width as f64, target.height as f64));
    let updated = {
        let mut cfg = state.config.lock().unwrap();
        cfg.save_bounds(target);
        cfg.get_settings()
    };
    broadcast_settings(app, &updated);
    set_overlay_mode(
        app,
        state,
        None,
        None,
        None,
        None,
        Some("Posisi direset ke tengah monitor utama"),
    );
}

fn do_open_settings(app: &AppHandle, state: &AppState) {
    if state.mode.lock().unwrap().edit_mode {
        do_toggle_edit_mode(app, state);
    }

    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        set_overlay_mode(app, state, None, None, Some(true), None, None);
        return;
    }

    let app_cl = app.clone();
    tauri::async_runtime::spawn(async move {
        let builder = WebviewWindowBuilder::new(
            &app_cl,
            "settings",
            WebviewUrl::App("index.html?window=settings".into()),
        )
        .title("Floating Lyrics — Settings")
        .inner_size(760.0, 600.0)
        .min_inner_size(640.0, 500.0)
        .resizable(true)
        .decorations(true)
        .visible(true);

        if let Ok(win) = builder.build() {
            let _ = win.set_focus();
            let st = app_cl.state::<AppState>();
            set_overlay_mode(&app_cl, &st, None, None, Some(true), None, None);
            let app_ev = app_cl.clone();
            win.on_window_event(move |event| {
                if let tauri::WindowEvent::Destroyed = event {
                    let st = app_ev.state::<AppState>();
                    set_overlay_mode(&app_ev, &st, None, None, Some(false), None, None);
                    std::thread::spawn(|| {
                        memory::trim_working_set();
                    });
                }
            });
        }
    });
}

#[tauri::command]
fn get_media_state(state: tauri::State<AppState>) -> MediaState {
    state.smtc.get_state()
}

#[tauri::command]
fn send_smtc_command(state: tauri::State<AppState>, command: SmtcCommand) {
    state.smtc.send_command(command);
}

#[tauri::command]
fn get_bridge_status(state: tauri::State<AppState>) -> BridgeStatus {
    state.smtc.get_status()
}

#[tauri::command]
fn restart_bridge(state: tauri::State<AppState>) {
    state.smtc.restart();
}

#[tauri::command]
async fn get_lyrics_state(state: tauri::State<'_, AppState>) -> Result<LyricsState, String> {
    Ok(state.lyrics.get_state().await)
}

#[tauri::command]
async fn adjust_lyrics_offset(
    state: tauri::State<'_, AppState>,
    delta_ms: i64,
) -> Result<LyricsState, String> {
    Ok(state.lyrics.adjust_offset(delta_ms).await)
}

#[tauri::command]
async fn reset_lyrics_offset(state: tauri::State<'_, AppState>) -> Result<LyricsState, String> {
    Ok(state.lyrics.reset_offset().await)
}

#[tauri::command]
async fn search_lyrics(
    state: tauri::State<'_, AppState>,
    query: String,
) -> Result<Vec<LrcLibRecord>, String> {
    Ok(state.lyrics.search_manual(&query).await)
}

#[tauri::command]
async fn select_manual_lyric(
    state: tauri::State<'_, AppState>,
    record: LrcLibRecord,
) -> Result<LyricsState, String> {
    Ok(state.lyrics.select_manual_lyric(record).await)
}

#[tauri::command]
fn get_overlay_mode(state: tauri::State<AppState>) -> OverlayModeState {
    state.mode.lock().unwrap().clone()
}

#[tauri::command]
fn set_interactive_hover(app: AppHandle, state: tauri::State<AppState>, inside: bool) {
    let should_sync = {
        let Ok(tr) = state.tracker.lock() else {
            return;
        };
        !inside && tr.active_interaction.is_none()
    };
    if should_sync {
        sync_ignore_cursor(&app, &state.tracker);
    }
}

#[tauri::command]
fn set_overlay_hover(state: tauri::State<AppState>, inside: bool) {
    if let Ok(mut tr) = state.tracker.lock() {
        if !inside {
            tr.cursor_inside_overlay = false;
        }
    }
}

#[tauri::command]
fn set_interactive_rects(
    app: AppHandle,
    state: tauri::State<AppState>,
    rects: Vec<InteractiveRect>,
) {
    if let Ok(mut tr) = state.tracker.lock() {
        tr.interactive_rects = rects;
    }
    sync_ignore_cursor(&app, &state.tracker);
}

#[tauri::command]
fn toggle_edit_mode(app: AppHandle, state: tauri::State<AppState>) {
    do_toggle_edit_mode(&app, &state);
}

#[tauri::command]
fn toggle_hard_lock(app: AppHandle, state: tauri::State<AppState>) {
    do_toggle_hard_lock(&app, &state);
}

#[tauri::command]
fn toggle_overlay_visibility(app: AppHandle, state: tauri::State<AppState>) {
    do_toggle_visibility(&app, &state);
}

#[tauri::command]
async fn toggle_settings(app: AppHandle, state: tauri::State<'_, AppState>, open: Option<bool>) -> Result<(), String> {
    if open == Some(false) {
        if let Some(win) = app.get_webview_window("settings") {
            let _ = win.close();
        }
        return Ok(());
    }
    do_open_settings(&app, &state);
    Ok(())
}

#[tauri::command]
fn reset_window_position(app: AppHandle, state: tauri::State<AppState>) {
    do_reset_position(&app, &state);
}

#[tauri::command]
fn get_settings(state: tauri::State<AppState>) -> AppSettings {
    state.config.lock().unwrap().get_settings()
}

#[tauri::command]
fn update_settings(app: AppHandle, state: tauri::State<AppState>, settings: AppSettings) {
    let normalized = state.config.lock().unwrap().update_settings(settings);

    if let Some(win) = app.get_webview_window("main") {
        let current = read_logical_bounds(&win);
        if let Some(cur) = current {
            if cur.width != normalized.layout.overlay_width
                || cur.height != normalized.layout.overlay_height
            {
                let _ = win.set_size(LogicalSize::new(
                    normalized.layout.overlay_width as f64,
                    normalized.layout.overlay_height as f64,
                ));
                let updated = WindowBounds {
                    x: cur.x,
                    y: cur.y,
                    width: normalized.layout.overlay_width,
                    height: normalized.layout.overlay_height,
                };
                state.config.lock().unwrap().save_bounds(updated);
            }
        }
    }

    let lang = normalized.language.clone();
    let lyrics = Arc::clone(&state.lyrics);
    tauri::async_runtime::spawn(async move {
        lyrics.update_language_config(lang).await;
    });

    let autostart = app.autolaunch();
    if normalized.general.launch_on_startup {
        let _ = autostart.enable();
    } else {
        let _ = autostart.disable();
    }

    broadcast_settings(&app, &normalized);
}

#[tauri::command]
fn reset_settings(app: AppHandle, state: tauri::State<AppState>) -> AppSettings {
    let reset = state.config.lock().unwrap().reset_settings();
    if let Some(win) = app.get_webview_window("main") {
        let bounds = state.config.lock().unwrap().get_initial_bounds(&win);
        apply_window_bounds(&win, bounds);
    }

    let lang = reset.language.clone();
    let lyrics = Arc::clone(&state.lyrics);
    tauri::async_runtime::spawn(async move {
        lyrics.update_language_config(lang).await;
    });

    let _ = app.autolaunch().disable();
    broadcast_settings(&app, &reset);
    set_overlay_mode(
        &app,
        &state,
        None,
        None,
        None,
        None,
        Some("Pengaturan direset ke default"),
    );
    reset
}

#[tauri::command]
fn get_installed_fonts() -> Vec<String> {
    get_installed_windows_fonts()
}

#[tauri::command]
fn start_drag(app: AppHandle, state: tauri::State<AppState>) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let mode = state.mode.lock().unwrap().clone();
    if !mode.edit_mode || mode.hard_locked {
        return;
    }
    let (Some((cx, cy)), Some(bounds)) = (get_cursor_pos(), read_physical_bounds(&win)) else {
        return;
    };
    if let Ok(mut tr) = state.tracker.lock() {
        tr.drag_session = Some(DragSession {
            cursor_x: cx,
            cursor_y: cy,
            bounds,
        });
        tr.active_interaction = Some(InteractionKind::Drag);
    }
    sync_ignore_cursor(&app, &state.tracker);
}

#[tauri::command]
fn update_drag(app: AppHandle, state: tauri::State<AppState>) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let Some((cx, cy)) = get_cursor_pos() else {
        return;
    };
    let next_bounds = {
        let tr = state.tracker.lock().unwrap();
        let Some(ref sess) = tr.drag_session else {
            return;
        };
        WindowBounds {
            x: sess.bounds.x + (cx - sess.cursor_x),
            y: sess.bounds.y + (cy - sess.cursor_y),
            width: sess.bounds.width,
            height: sess.bounds.height,
        }
    };
    apply_physical_bounds(&win, next_bounds);
}

#[tauri::command]
fn end_drag(app: AppHandle, state: tauri::State<AppState>) {
    if let Ok(mut tr) = state.tracker.lock() {
        tr.drag_session = None;
        if tr.active_interaction == Some(InteractionKind::Drag) {
            tr.active_interaction = None;
        }
    }
    sync_ignore_cursor(&app, &state.tracker);
    if let Some(win) = app.get_webview_window("main") {
        if let Some(bounds) = read_logical_bounds(&win) {
            state.config.lock().unwrap().save_bounds(bounds);
        }
    }
}

#[tauri::command]
fn start_resize(app: AppHandle, state: tauri::State<AppState>, direction: ResizeDirection) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let mode = state.mode.lock().unwrap().clone();
    if !mode.edit_mode || mode.hard_locked {
        return;
    }
    let (Some((cx, cy)), Some(bounds)) = (get_cursor_pos(), read_physical_bounds(&win)) else {
        return;
    };
    if let Ok(mut tr) = state.tracker.lock() {
        tr.resize_session = Some(ResizeSession {
            cursor_x: cx,
            cursor_y: cy,
            bounds,
            direction,
        });
        tr.active_interaction = Some(InteractionKind::Resize);
    }
    sync_ignore_cursor(&app, &state.tracker);
}

#[tauri::command]
fn update_resize(app: AppHandle, state: tauri::State<AppState>) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let Some((cx, cy)) = get_cursor_pos() else {
        return;
    };
    let scale = win.scale_factor().unwrap_or(1.0);
    let next_bounds = {
        let tr = state.tracker.lock().unwrap();
        let Some(ref sess) = tr.resize_session else {
            return;
        };
        compute_resize_bounds(
            sess.bounds,
            sess.direction,
            cx - sess.cursor_x,
            cy - sess.cursor_y,
            scale,
        )
    };
    apply_physical_bounds(&win, next_bounds);
}

#[tauri::command]
fn end_resize(app: AppHandle, state: tauri::State<AppState>) {
    if let Ok(mut tr) = state.tracker.lock() {
        tr.resize_session = None;
        if tr.active_interaction == Some(InteractionKind::Resize) {
            tr.active_interaction = None;
        }
    }
    sync_ignore_cursor(&app, &state.tracker);
    if let Some(win) = app.get_webview_window("main") {
        if let Some(bounds) = read_logical_bounds(&win) {
            let updated = {
                let mut cfg = state.config.lock().unwrap();
                cfg.save_bounds(bounds);
                cfg.get_settings()
            };
            broadcast_settings(&app, &updated);
        }
    }
}

#[tauri::command]
fn close_app(app: AppHandle) {
    app.exit(0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let st = app.state::<AppState>();
            let visible = st.mode.lock().unwrap().overlay_visible;
            if !visible {
                do_toggle_visibility(app, &st);
            } else if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let st = app.state::<AppState>();
                    let s_edit = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyE);
                    let s_lock = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyL);
                    let s_hide = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyH);

                    if shortcut == &s_edit {
                        do_toggle_edit_mode(app, &st);
                    } else if shortcut == &s_lock {
                        do_toggle_hard_lock(app, &st);
                    } else if shortcut == &s_hide {
                        do_toggle_visibility(app, &st);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("FloatingLyricsRust"));
            let config_store = ConfigStore::load(app_data_dir.clone());
            let initial_settings = config_store.get_settings();

            let lyrics = Arc::new(LyricsService::new(
                app.handle().clone(),
                app_data_dir,
                initial_settings.language.clone(),
            ));
            let smtc = SmtcController::start(app.handle().clone(), Arc::clone(&lyrics));
            let tracker = Arc::new(Mutex::new(CursorTrackerState {
                overlay_visible: true,
                ..Default::default()
            }));

            let edit_item =
                CheckMenuItem::with_id(app, "edit", "Toggle Edit Mode", true, false, Some("Ctrl+Shift+E"))?;
            let lock_item =
                CheckMenuItem::with_id(app, "lock", "Toggle Hard Lock", true, false, Some("Ctrl+Shift+L"))?;
            let visible_item = CheckMenuItem::with_id(
                app,
                "visible",
                "Show/Hide Overlay",
                true,
                true,
                Some("Ctrl+Shift+H"),
            )?;
            let settings_item = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
            let reset_item = MenuItem::with_id(app, "reset", "Reset Position", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

            let tray_menu = Menu::with_items(
                app,
                &[
                    &settings_item,
                    &edit_item,
                    &lock_item,
                    &visible_item,
                    &PredefinedMenuItem::separator(app)?,
                    &reset_item,
                    &PredefinedMenuItem::separator(app)?,
                    &quit_item,
                ],
            )?;

            let tray_icon = Image::from_bytes(include_bytes!("../icons/tray-icon.png"))
                .unwrap_or_else(|_| app.default_window_icon().unwrap().clone());

            let _tray = TrayIconBuilder::with_id("main-tray")
                .icon(tray_icon)
                .tooltip("Floating Lyrics v0.3.0 (Rust)")
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        let st = app.state::<AppState>();
                        do_open_settings(app, &st);
                    }
                })
                .on_menu_event(|app, event| {
                    let st = app.state::<AppState>();
                    match event.id.as_ref() {
                        "settings" => do_open_settings(app, &st),
                        "edit" => {
                            do_toggle_edit_mode(app, &st);
                        }
                        "lock" => {
                            do_toggle_hard_lock(app, &st);
                        }
                        "visible" => {
                            do_toggle_visibility(app, &st);
                        }
                        "reset" => do_reset_position(app, &st),
                        "quit" => app.exit(0),
                        _ => {}
                    }
                })
                .build(app)?;

            let state = AppState {
                config: Mutex::new(config_store),
                mode: Mutex::new(OverlayModeState::default()),
                tracker: Arc::clone(&tracker),
                smtc,
                lyrics,
                tray_handles: Mutex::new(Some(TrayMenuHandles {
                    edit_item,
                    lock_item,
                    visible_item,
                })),
            };

            if let Some(win) = app.get_webview_window("main") {
                if let Ok(mut tr) = tracker.lock() {
                    tr.hwnd_raw = win.hwnd().ok().map(|h| h.0 as isize).unwrap_or(0);
                    tr.scale_factor = win.scale_factor().unwrap_or(1.0);
                }
                let tracker_ev = Arc::clone(&tracker);
                win.on_window_event(move |event| {
                    if let tauri::WindowEvent::ScaleFactorChanged { scale_factor, .. } = event {
                        if let Ok(mut tr) = tracker_ev.lock() {
                            tr.scale_factor = *scale_factor;
                        }
                    }
                });
                let bounds = state.config.lock().unwrap().get_initial_bounds(&win);
                let _ = win.set_position(tauri::PhysicalPosition::new(bounds.x, bounds.y));
                let _ = win.set_size(LogicalSize::new(bounds.width as f64, bounds.height as f64));
                let _ = win.set_ignore_cursor_events(true);
                let _ = win.show();
            }

            app.manage(state);

            let _ = app.global_shortcut().register(Shortcut::new(
                Some(Modifiers::CONTROL | Modifiers::SHIFT),
                Code::KeyE,
            ));
            let _ = app.global_shortcut().register(Shortcut::new(
                Some(Modifiers::CONTROL | Modifiers::SHIFT),
                Code::KeyL,
            ));
            let _ = app.global_shortcut().register(Shortcut::new(
                Some(Modifiers::CONTROL | Modifiers::SHIFT),
                Code::KeyH,
            ));

            spawn_cursor_tracker(app.handle().clone(), tracker);

            // Trim unused startup working-set pages once UI settles (fonts enumerate lazily on Settings open)
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_secs(3));
                memory::trim_working_set();
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_media_state,
            send_smtc_command,
            get_bridge_status,
            restart_bridge,
            get_lyrics_state,
            adjust_lyrics_offset,
            reset_lyrics_offset,
            search_lyrics,
            select_manual_lyric,
            get_overlay_mode,
            set_interactive_hover,
            set_overlay_hover,
            set_interactive_rects,
            toggle_edit_mode,
            toggle_hard_lock,
            toggle_overlay_visibility,
            toggle_settings,
            reset_window_position,
            get_settings,
            update_settings,
            reset_settings,
            get_installed_fonts,
            start_drag,
            update_drag,
            end_drag,
            start_resize,
            update_resize,
            end_resize,
            close_app,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Floating Lyrics (Rust)");
}
