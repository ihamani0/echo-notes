//! System tray icon with quick actions. Closing the windows keeps Echo Notes
//! running here so recordings and notes are never interrupted.

use crate::commands;
use crate::events;
use crate::pipeline;
use crate::state::{AppState, OverlayMode, SessionPhase};
use tauri::menu::MenuBuilder;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let menu = MenuBuilder::new(app)
        .text("show-control", "Open Echo Notes")
        .text("toggle-recording", "Start / Stop Recording")
        .text("toggle-overlay", "Show / Hide Overlay")
        .text("toggle-interactive", "Allow Overlay Mouse Input")
        .separator()
        .text("screen-assist", "Screen Assist")
        .text("screen-capture", "Capture & Solve")
        .text("screen-add-page", "Add Page")
        .text("screen-solve-pages", "Solve Pages")
        .text("screen-loop", "Toggle Screen Loop")
        .separator()
        .text("quit", "Quit Echo Notes")
        .build()?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Echo Notes")
        .menu(&menu)
        .menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show-control" => show_control(app),
            "toggle-recording" => toggle_recording(app),
            "toggle-overlay" => toggle_overlay(app),
            "toggle-interactive" => {
                let state = app.state::<AppState>();
                let next = !state.is_interactive();
                pipeline::apply_overlay_interactive(app, next);
            }
            "screen-assist" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = commands::screen_toggle_impl(&app).await {
                        tracing::warn!("Screen Assist toggle failed: {err}");
                        events::emit_error(&app, &err);
                    }
                });
            }
            "screen-capture" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = commands::capture_and_solve_impl(&app).await {
                        tracing::warn!("Capture & Solve failed: {err}");
                        events::emit_error(&app, &err);
                    }
                });
            }
            "screen-add-page" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = commands::add_page_impl(&app).await {
                        tracing::warn!("Add Page failed: {err}");
                        events::emit_error(&app, &err);
                    }
                });
            }
            "screen-solve-pages" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = commands::solve_pages_impl(&app).await {
                        tracing::warn!("Solve Pages failed: {err}");
                        events::emit_error(&app, &err);
                    }
                });
            }
            "screen-loop" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = commands::screen_loop_toggle_impl(&app).await {
                        tracing::warn!("Screen loop toggle failed: {err}");
                        events::emit_error(&app, &err);
                    }
                });
            }
            "quit" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = commands::quit_app(app.clone()).await {
                        tracing::warn!("quit failed: {err}");
                        app.exit(0);
                    }
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => show_control(tray.app_handle()),
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => show_control(tray.app_handle()),
            _ => {}
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)?;
    Ok(())
}

fn show_control(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("control") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn toggle_overlay(app: &AppHandle) {
    let state = app.state::<AppState>();
    if state.overlay_mode() == OverlayMode::Screen {
        // In Screen Assist, toggle the compact card.
        if let Some(screen) = app.get_webview_window("screen-overlay") {
            if screen.is_visible().unwrap_or(false) {
                let _ = screen.hide();
                let _ = screen.set_ignore_cursor_events(true);
                state.set_hover_inside(false);
                events::emit_hover_state(app, false);
            } else {
                commands::show_screen_overlay(app);
            }
        }
        return;
    }
    let Some(overlay) = app.get_webview_window("overlay") else {
        return;
    };
    let cfg = state.config_snapshot();
    let visible = overlay.is_visible().unwrap_or(false);
    if visible {
        let _ = overlay.hide();
    } else {
        pipeline::show_overlay(app, &cfg);
    }
}

fn toggle_recording(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let phase = app.state::<AppState>().status_snapshot().state;
        let result = match phase {
            SessionPhase::Recording | SessionPhase::Starting => {
                commands::stop_recording_impl(&app).await
            }
            SessionPhase::Stopping => Ok(()),
            _ => commands::start_recording_impl(&app).await,
        };
        if let Err(err) = result {
            events::emit_error(&app, &err);
        }
    });
}
