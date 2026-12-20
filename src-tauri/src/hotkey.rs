//! Global shortcut registration for recording and Screen Assist.

use crate::commands;
use crate::config::AppConfig;
use crate::events;
use crate::state::{AppState, SessionPhase};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    ToggleRecording,
    CaptureSolve,
    AddPage,
    SolvePages,
    ToggleOverlayMode,
    ToggleScreenLoop,
}

impl Action {
    fn setting_name(self) -> &'static str {
        match self {
            Self::ToggleRecording => "Global shortcut",
            Self::CaptureSolve => "Capture & Solve shortcut",
            Self::AddPage => "Add page shortcut",
            Self::SolvePages => "Solve pages shortcut",
            Self::ToggleOverlayMode => "Screen Assist toggle shortcut",
            Self::ToggleScreenLoop => "Screen loop shortcut",
        }
    }

    fn example(self) -> &'static str {
        match self {
            Self::ToggleRecording => "CommandOrControl+Shift+E",
            Self::CaptureSolve => "CommandOrControl+Shift+Q",
            Self::AddPage => "CommandOrControl+Shift+A",
            Self::SolvePages => "CommandOrControl+Shift+S",
            Self::ToggleOverlayMode => "CommandOrControl+Shift+1",
            Self::ToggleScreenLoop => "CommandOrControl+Shift+L",
        }
    }
}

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

fn parse_shortcut(action: Action, value: &str) -> Result<Shortcut, String> {
    let shortcut = value.trim();
    if shortcut.is_empty() {
        return Err(format!(
            "{} cannot be empty. Enter a combination such as {}.",
            action.setting_name(),
            action.example()
        ));
    }
    let parsed: Shortcut = shortcut.parse().map_err(|_| match action {
        Action::ToggleRecording => format!(
            "`{shortcut}` is not a valid shortcut. Use a combination such as {}.",
            action.example()
        ),
        _ => format!(
            "`{shortcut}` is not a valid shortcut for the {}. Use a combination such as {}.",
            action.setting_name().to_lowercase(),
            action.example()
        ),
    })?;
    let has_modifier = parsed
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER);
    if !has_modifier && !is_function_key(parsed.key) {
        return Err(format!(
            "`{shortcut}` needs Ctrl, Alt, or Win, or use a function key (F1-F24) on its own."
        ));
    }
    Ok(parsed)
}

fn validated_specs(cfg: &AppConfig) -> Result<Vec<(Action, Shortcut)>, String> {
    let entries = [
        (Action::ToggleRecording, cfg.global_shortcut.as_str()),
        (Action::CaptureSolve, cfg.screen.capture_hotkey.as_str()),
        (Action::AddPage, cfg.screen.add_page_hotkey.as_str()),
        (Action::SolvePages, cfg.screen.solve_hotkey.as_str()),
        (Action::ToggleOverlayMode, cfg.screen.mode_hotkey.as_str()),
        (Action::ToggleScreenLoop, cfg.screen.loop_hotkey.as_str()),
    ];
    let mut parsed: Vec<(Action, Shortcut)> = Vec::with_capacity(entries.len());
    for (action, value) in entries {
        let shortcut = parse_shortcut(action, value)?;
        if let Some((other_action, _)) = parsed
            .iter()
            .find(|(_, existing)| *existing == shortcut)
        {
            return Err(format!(
                "Each shortcut must be unique: `{}` is assigned to both the {} and the {}.",
                value.trim(),
                other_action.setting_name().to_lowercase(),
                action.setting_name().to_lowercase()
            ));
        }
        parsed.push((action, shortcut));
    }
    Ok(parsed)
}

fn register_validated(app: &AppHandle, specs: &[(Action, Shortcut)]) -> Result<(), String> {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();
    for &(action, shortcut) in specs {
        let display = shortcut.to_string();
        let result = manager.on_shortcut(shortcut, move |app, _shortcut, event| {
            // The OS reports both press and release; only act on the press.
            if !matches!(event.state, ShortcutState::Pressed) {
                return;
            }
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                handle(&app, action).await;
            });
        });
        if let Err(err) = result {
            let _ = manager.unregister_all();
            return Err(format!(
                "Could not register `{display}` for the {} (it may already be in use by another app): {err}",
                action.setting_name().to_lowercase()
            ));
        }
    }
    Ok(())
}

/// Validate and register all global shortcuts, restoring `previous` if registration fails.
pub fn register_all(
    app: &AppHandle,
    cfg: &AppConfig,
    previous: Option<&AppConfig>,
) -> Result<(), String> {
    let specs = validated_specs(cfg)?;
    if let Err(err) = register_validated(app, &specs) {
        if let Some(previous_cfg) = previous {
            let restored = validated_specs(previous_cfg).and_then(|prev| register_validated(app, &prev));
            if let Err(restore_err) = restored {
                tracing::warn!("Could not restore previous global shortcuts: {restore_err}");
            }
        } else {
            tracing::warn!("{err}");
        }
        return Err(err);
    }
    Ok(())
}

/// Remove every shortcut registered by this app (used when quitting).
pub fn unregister_all(app: &AppHandle) {
    if let Err(err) = app.global_shortcut().unregister_all() {
        tracing::warn!("Could not unregister global shortcuts: {err}");
    }
}

async fn handle(app: &AppHandle, action: Action) {
    match action {
        Action::ToggleRecording => handle_recording(app).await,
        Action::CaptureSolve => {
            if let Err(err) = commands::capture_and_solve_impl(app).await {
                tracing::warn!("Capture & Solve shortcut failed: {err}");
                events::emit_error(app, &err);
            }
        }
        Action::AddPage => {
            if let Err(err) = commands::add_page_impl(app).await {
                tracing::warn!("Add page shortcut failed: {err}");
                events::emit_error(app, &err);
            }
        }
        Action::SolvePages => {
            if let Err(err) = commands::solve_pages_impl(app).await {
                tracing::warn!("Solve pages shortcut failed: {err}");
                events::emit_error(app, &err);
            }
        }
        Action::ToggleOverlayMode => {
            if let Err(err) = commands::screen_toggle_impl(app).await {
                tracing::warn!("Screen Assist toggle failed: {err}");
                events::emit_error(app, &err);
            }
        }
        Action::ToggleScreenLoop => {
            if let Err(err) = commands::screen_loop_toggle_impl(app).await {
                tracing::warn!("Screen loop shortcut failed: {err}");
                events::emit_error(app, &err);
            }
        }
    }
}

async fn handle_recording(app: &AppHandle) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcuts_are_valid_and_unique() {
        let cfg = AppConfig::default();
        let specs = validated_specs(&cfg).expect("defaults valid");
        assert_eq!(specs.len(), 6);
    }

    #[test]
    fn duplicate_shortcuts_are_rejected() {
        let mut cfg = AppConfig::default();
        cfg.screen.capture_hotkey = cfg.global_shortcut.clone();
        let err = validated_specs(&cfg).unwrap_err();
        assert!(err.contains("Each shortcut must be unique"));

        let mut cfg = AppConfig::default();
        cfg.screen.solve_hotkey = cfg.screen.add_page_hotkey.clone();
        let err = validated_specs(&cfg).unwrap_err();
        assert!(err.contains("Each shortcut must be unique"));
    }

    #[test]
    fn empty_and_modifierless_shortcuts_are_rejected() {
        let mut cfg = AppConfig::default();
        cfg.screen.capture_hotkey = "  ".into();
        assert!(validated_specs(&cfg).unwrap_err().contains("cannot be empty"));

        let mut cfg = AppConfig::default();
        cfg.screen.add_page_hotkey = "A".into();
        assert!(validated_specs(&cfg)
            .unwrap_err()
            .contains("needs Ctrl, Alt, or Win"));

        let mut cfg = AppConfig::default();
        cfg.screen.solve_hotkey = "S".into();
        assert!(validated_specs(&cfg)
            .unwrap_err()
            .contains("needs Ctrl, Alt, or Win"));

        let mut cfg = AppConfig::default();
        cfg.screen.mode_hotkey = "F9".into();
        assert!(validated_specs(&cfg).is_ok());
    }
}
