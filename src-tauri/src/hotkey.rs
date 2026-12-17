//! Global shortcut registration (default Ctrl/Cmd+Shift+E) for toggling recording.

use crate::commands;
use crate::events;
use crate::state::{AppState, SessionPhase};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

fn is_function_key(code: Code) -> bool {
    matches!(
        code,
        Code::F1
            | Code::F2
            | Code::F3
            | Code::F4
            | Code::F5
            | Code::F6
            | Code::F7
            | Code::F8
            | Code::F9
            | Code::F10
            | Code::F11
            | Code::F12
            | Code::F13
            | Code::F14
            | Code::F15
            | Code::F16
            | Code::F17
            | Code::F18
            | Code::F19
            | Code::F20
            | Code::F21
            | Code::F22
            | Code::F23
            | Code::F24
    )
}

/// Validate and register `shortcut`, replacing any shortcut previously registered by this app.
pub fn register(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    let shortcut = shortcut.trim();
    if shortcut.is_empty() {
        return Err("Global shortcut cannot be empty.".to_string());
    }
    let parsed: Shortcut = shortcut.parse().map_err(|_| {
        format!(
            "`{shortcut}` is not a valid shortcut. Use a combination such as CommandOrControl+Shift+E."
        )
    })?;
    let has_modifier = parsed
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER);
    if !has_modifier && !is_function_key(parsed.key) {
        return Err(format!(
            "`{shortcut}` needs Ctrl, Alt, or Win, or use a function key (F1-F24) on its own."
        ));
    }

    let manager = app.global_shortcut();
    let _ = manager.unregister_all();
    manager
        .on_shortcut(shortcut, |app, _shortcut, event| {
            // The OS reports both press and release; only act on the press.
            if matches!(event.state, ShortcutState::Pressed) {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    handle(&app).await;
                });
            }
        })
        .map_err(|err| {
            format!(
                "Could not register `{shortcut}` as the global shortcut (it may already be in use by another app): {err}"
            )
        })
}

async fn handle(app: &AppHandle) {
    let phase = app.state::<AppState>().status_snapshot().state;
    match phase {
        SessionPhase::Recording | SessionPhase::Starting => {
            if let Err(err) = commands::stop_recording_impl(app).await {
                tracing::warn!("shortcut stop failed: {err}");
                events::emit_error(app, &err);
            }
        }
        SessionPhase::Idle | SessionPhase::Error => {
            if let Err(err) = commands::start_recording_impl(app).await {
                tracing::warn!("shortcut start failed: {err}");
                events::emit_error(app, &err);
            }
        }
        SessionPhase::Stopping => {}
    }
}
