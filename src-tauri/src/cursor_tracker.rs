use crate::settings::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};
use crate::types::{InteractiveRect, ResizeDirection, WindowBounds};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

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

#[derive(Default)]
pub struct CursorTrackerState {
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

pub fn get_cursor_pos() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    let ok = unsafe { GetCursorPos(&mut pt) };
    if ok.is_ok() {
        Some((pt.x, pt.y))
    } else {
        None
    }
}

pub fn sync_ignore_cursor(app: &AppHandle, state: &mut CursorTrackerState) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };

    if state.hard_locked || !state.overlay_visible {
        if state.last_ignore_cursor != Some(true) {
            state.last_ignore_cursor = Some(true);
            let _ = win.set_ignore_cursor_events(true);
        }
        return;
    }

    if state.edit_mode || state.active_interaction.is_some() {
        if state.last_ignore_cursor != Some(false) {
            state.last_ignore_cursor = Some(false);
            let _ = win.set_ignore_cursor_events(false);
        }
        return;
    }

    let mut in_rect = false;
    if let (Some((cx, cy)), Ok(pos), Ok(scale)) =
        (get_cursor_pos(), win.outer_position(), win.scale_factor())
    {
        let rel_x = (cx - pos.x) as f64 / scale;
        let rel_y = (cy - pos.y) as f64 / scale;
        in_rect = state.interactive_rects.iter().any(|r| {
            rel_x >= r.x && rel_x <= r.x + r.width && rel_y >= r.y && rel_y <= r.y + r.height
        });
    }

    let should_ignore = !in_rect;
    if state.last_ignore_cursor != Some(should_ignore) {
        state.last_ignore_cursor = Some(should_ignore);
        let _ = win.set_ignore_cursor_events(should_ignore);
    }
}

pub fn spawn_cursor_tracker(app: AppHandle, tracker: Arc<Mutex<CursorTrackerState>>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(35));

        let Some(win) = app.get_webview_window("main") else {
            continue;
        };
        let Ok(mut state) = tracker.lock() else {
            continue;
        };

        if state.hard_locked || !state.overlay_visible {
            if state.cursor_inside_overlay {
                state.cursor_inside_overlay = false;
                let _ = win.emit("overlay:cursor-left", ());
            }
            sync_ignore_cursor(&app, &mut state);
            continue;
        }

        if state.active_interaction.is_some() {
            continue;
        }

        if let (Some((cx, cy)), Ok(pos), Ok(size)) =
            (get_cursor_pos(), win.outer_position(), win.outer_size())
        {
            let inside = cx >= pos.x
                && cx < pos.x + size.width as i32
                && cy >= pos.y
                && cy < pos.y + size.height as i32;

            if inside && !state.cursor_inside_overlay {
                state.cursor_inside_overlay = true;
                let _ = win.emit("overlay:cursor-enter", ());
            } else if !inside && state.cursor_inside_overlay {
                state.cursor_inside_overlay = false;
                let _ = win.emit("overlay:cursor-left", ());
            }
        }

        sync_ignore_cursor(&app, &mut state);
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
