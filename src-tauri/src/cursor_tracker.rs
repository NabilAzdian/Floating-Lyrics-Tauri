use crate::settings::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};
use crate::types::{InteractiveRect, ResizeDirection, WindowBounds};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionKind {
    Drag,
    Resize,
}

pub struct DragSession {
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub bounds: WindowBounds,
}

pub struct ResizeSession {
    pub cursor_x: i32,
    pub cursor_y: i32,
    pub bounds: WindowBounds,
    pub direction: ResizeDirection,
}

pub struct CursorTrackerState {
    pub hwnd_raw: isize,
    pub scale_factor: f64,
    pub hard_locked: bool,
    pub edit_mode: bool,
    pub overlay_visible: bool,
    pub active_interaction: Option<InteractionKind>,
    pub interactive_rects: Vec<InteractiveRect>,
    pub cursor_inside_overlay: bool,
    pub last_ignore_cursor: Option<bool>,
    pub drag_session: Option<DragSession>,
    pub resize_session: Option<ResizeSession>,
}

impl Default for CursorTrackerState {
    fn default() -> Self {
        Self {
            hwnd_raw: 0,
            scale_factor: 1.0,
            hard_locked: false,
            edit_mode: false,
            overlay_visible: true,
            active_interaction: None,
            interactive_rects: Vec::new(),
            cursor_inside_overlay: false,
            last_ignore_cursor: None,
            drag_session: None,
            resize_session: None,
        }
    }
}

pub fn get_cursor_pos() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    let ok = unsafe { GetCursorPos(&mut pt) };
    if ok.is_ok() {
        Some((pt.x, pt.y))
    } else {
        None
    }
}

pub fn get_window_rect(hwnd_raw: isize) -> Option<WindowBounds> {
    if hwnd_raw == 0 {
        return None;
    }
    let mut rect = RECT::default();
    let ok = unsafe { GetWindowRect(HWND(hwnd_raw as *mut _), &mut rect) };
    if ok.is_ok() {
        Some(WindowBounds {
            x: rect.left,
            y: rect.top,
            width: (rect.right - rect.left).max(0) as u32,
            height: (rect.bottom - rect.top).max(0) as u32,
        })
    } else {
        None
    }
}

fn compute_desired_ignore(state: &CursorTrackerState, cursor: Option<(i32, i32)>) -> bool {
    if state.hard_locked || !state.overlay_visible {
        return true;
    }
    if state.edit_mode || state.active_interaction.is_some() {
        return false;
    }
    let Some((cx, cy)) = cursor else {
        return true;
    };
    let Some(b) = get_window_rect(state.hwnd_raw) else {
        return true;
    };
    let scale = if state.scale_factor.is_finite() && state.scale_factor > 0.0 {
        state.scale_factor
    } else {
        1.0
    };
    let rel_x = (cx - b.x) as f64 / scale;
    let rel_y = (cy - b.y) as f64 / scale;
    let in_rect = state.interactive_rects.iter().any(|r| {
        rel_x >= r.x && rel_x <= r.x + r.width && rel_y >= r.y && rel_y <= r.y + r.height
    });
    !in_rect
}

/// Computes desired click-through state under a short lock, then applies it
/// to the Tauri window *after* dropping the lock to prevent AB-BA deadlocks.
pub fn sync_ignore_cursor(app: &AppHandle, tracker: &Arc<Mutex<CursorTrackerState>>) {
    let cursor = get_cursor_pos();
    let next_ignore = {
        let Ok(mut state) = tracker.lock() else {
            return;
        };
        let desired = compute_desired_ignore(&state, cursor);
        if state.last_ignore_cursor != Some(desired) {
            state.last_ignore_cursor = Some(desired);
            Some(desired)
        } else {
            None
        }
    };

    if let Some(should_ignore) = next_ignore {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.set_ignore_cursor_events(should_ignore);
        }
    }
}

pub fn spawn_cursor_tracker(app: AppHandle, tracker: Arc<Mutex<CursorTrackerState>>) {
    std::thread::spawn(move || {
        let mut sleep_ms = 60u64;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(sleep_ms));

            let cursor = get_cursor_pos();

            let (emit_event, next_ignore, next_sleep_ms) = {
                let Ok(mut state) = tracker.lock() else {
                    continue;
                };

                if state.hard_locked || !state.overlay_visible {
                    let emit = if state.cursor_inside_overlay {
                        state.cursor_inside_overlay = false;
                        Some("overlay:cursor-left")
                    } else {
                        None
                    };
                    let desired = true;
                    let ig = if state.last_ignore_cursor != Some(desired) {
                        state.last_ignore_cursor = Some(desired);
                        Some(desired)
                    } else {
                        None
                    };
                    (emit, ig, 250u64)
                } else if state.active_interaction.is_some() {
                    (None, None, 30u64)
                } else {
                    let mut emit = None;
                    if let (Some((cx, cy)), Some(b)) = (cursor, get_window_rect(state.hwnd_raw)) {
                        let inside = cx >= b.x
                            && cx < b.x + b.width as i32
                            && cy >= b.y
                            && cy < b.y + b.height as i32;
                        if inside && !state.cursor_inside_overlay {
                            state.cursor_inside_overlay = true;
                            emit = Some("overlay:cursor-enter");
                        } else if !inside && state.cursor_inside_overlay {
                            state.cursor_inside_overlay = false;
                            emit = Some("overlay:cursor-left");
                        }
                    }
                    let desired = compute_desired_ignore(&state, cursor);
                    let ig = if state.last_ignore_cursor != Some(desired) {
                        state.last_ignore_cursor = Some(desired);
                        Some(desired)
                    } else {
                        None
                    };
                    let interval = if state.cursor_inside_overlay { 30u64 } else { 60u64 };
                    (emit, ig, interval)
                }
            };
            sleep_ms = next_sleep_ms;

            if emit_event.is_some() || next_ignore.is_some() {
                if let Some(win) = app.get_webview_window("main") {
                    if let Some(ev) = emit_event {
                        let _ = win.emit(ev, ());
                    }
                    if let Some(should_ignore) = next_ignore {
                        let _ = win.set_ignore_cursor_events(should_ignore);
                    }
                }
            }
        }
    });
}

pub fn compute_resize_bounds(
    bounds: WindowBounds,
    direction: ResizeDirection,
    dx: i32,
    dy: i32,
    scale: f64,
) -> WindowBounds {
    let min_w = (MIN_WINDOW_WIDTH as f64 * scale).round() as i32;
    let min_h = (MIN_WINDOW_HEIGHT as f64 * scale).round() as i32;

    let mut x = bounds.x;
    let mut y = bounds.y;
    let mut w = bounds.width as i32;
    let mut h = bounds.height as i32;

    match direction {
        ResizeDirection::E | ResizeDirection::Ne | ResizeDirection::Se => {
            w = (w + dx).max(min_w);
        }
        ResizeDirection::W | ResizeDirection::Nw | ResizeDirection::Sw => {
            let next_w = (w - dx).max(min_w);
            x += w - next_w;
            w = next_w;
        }
        _ => {}
    }

    match direction {
        ResizeDirection::S | ResizeDirection::Se | ResizeDirection::Sw => {
            h = (h + dy).max(min_h);
        }
        ResizeDirection::N | ResizeDirection::Ne | ResizeDirection::Nw => {
            let next_h = (h - dy).max(min_h);
            y += h - next_h;
            h = next_h;
        }
        _ => {}
    }

    WindowBounds {
        x,
        y,
        width: w.max(1) as u32,
        height: h.max(1) as u32,
    }
}

pub fn apply_physical_bounds(win: &tauri::WebviewWindow, bounds: WindowBounds) {
    let _ = win.set_position(PhysicalPosition::new(bounds.x, bounds.y));
    let _ = win.set_size(PhysicalSize::new(bounds.width, bounds.height));
}
