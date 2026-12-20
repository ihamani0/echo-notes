//! Hover-to-interact for the compact Screen Assist card.
//!
//! The `screen-overlay` window is click-through by default. The global mouse
//! hook feeds cursor positions here; only when the cursor enters or leaves the
//! tracked window rectangle does the window's click-through state change and a
//! `hover:state` event go out to the frontend.

use crate::events;
use crate::state::{AppState, OverlayMode, ScreenOverlayRect};
use crate::win32;
use tauri::{AppHandle, Manager};

/// Read the screen-overlay window rectangle and store it for hover detection.
pub fn sync_rect_from_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("screen-overlay") else {
        return;
    };
    let (Ok(position), Ok(size)) = (window.outer_position(), window.outer_size()) else {
        return;
    };
    app.state::<AppState>().set_screen_overlay_rect(ScreenOverlayRect {
        x: position.x,
        y: position.y,
        width: size.width as i32,
        height: size.height as i32,
    });
}

fn apply(app: &AppHandle, x: i32, y: i32, left_down: bool) {
    let state = app.state::<AppState>();
    if state.overlay_mode() != OverlayMode::Screen {
        return;
    }
    let Some(window) = app.get_webview_window("screen-overlay") else {
        return;
    };
    let visible = window.is_visible().unwrap_or(false);
    let rect = state.screen_overlay_rect_snapshot();
    let mut inside = visible && rect.contains(x, y);
    // Keep the card interactive while the header is being dragged, even if the
    // cursor briefly leaves the window rectangle.
    if left_down && state.hover_inside() {
        inside = true;
    }
    if inside == state.hover_inside() {
        return;
    }
    state.set_hover_inside(inside);
    let _ = window.set_ignore_cursor_events(!inside);
    events::emit_hover_state(app, inside);
}

/// Handle a cursor update from the mouse hook.
pub fn handle_cursor(app: &AppHandle, x: i32, y: i32, left_down: bool) {
    apply(app, x, y, left_down);
}

/// Re-evaluate hover for the current cursor position, for example after the
/// card is shown or moved.
pub fn refresh(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.overlay_mode() != OverlayMode::Screen {
        return;
    }
    match win32::cursor_position() {
        Some((x, y)) => apply(app, x, y, win32::left_button_down()),
        None => {
            // Without a cursor hook (non-Windows), keep the card click-through.
            if state.hover_inside() {
                state.set_hover_inside(false);
                if let Some(window) = app.get_webview_window("screen-overlay") {
                    let _ = window.set_ignore_cursor_events(true);
                }
                events::emit_hover_state(app, false);
            }
        }
    }
}
