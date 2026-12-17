//! Tauri commands exposed to the React frontends.

use crate::audio::{self, AudioDeviceInfo};
use crate::config::{self, AppConfig, AppInfo};
use crate::events;
use crate::llm;
use crate::pipeline::{self, PipelineCommand};
use crate::session;
use crate::state::{AppState, SessionPhase, SessionSnapshot, SessionStatus};
use crate::win32;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};
use tokio::sync::oneshot;

async fn pipeline_request(
    app: &AppHandle,
    make: impl FnOnce(oneshot::Sender<Result<(), String>>) -> PipelineCommand,
    timeout: Duration,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let sender = state
        .pipeline_tx
        .lock()
        .map_err(|_| "The recording service is unavailable.".to_string())?
        .clone();
    let Some(sender) = sender else {
        return Err("The recording service is not running.".to_string());
    };
    let (reply_tx, reply_rx) = oneshot::channel();
    sender
        .send(make(reply_tx))
        .await
        .map_err(|_| "The recording service is not available.".to_string())?;
    match tokio::time::timeout(timeout, reply_rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err("The recording service stopped unexpectedly.".to_string()),
        Err(_) => Err("The recording service did not respond in time.".to_string()),
    }
}

/// Start a recording session. Shared by the command and the global hotkey/tray handlers.
pub async fn start_recording_impl(app: &AppHandle) -> Result<(), String> {
    pipeline_request(
        app,
        |reply| PipelineCommand::Start { reply },
        Duration::from_secs(40),
    )
    .await
}

/// Stop the active recording session and wait for the session file to be finalized.
pub async fn stop_recording_impl(app: &AppHandle) -> Result<(), String> {
    pipeline_request(
        app,
        |reply| PipelineCommand::Stop { reply },
        Duration::from_secs(25),
    )
    .await
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.config_snapshot()
}

#[tauri::command]
pub fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    let next = config.normalized();
    if next.global_shortcut.is_empty() {
        return Err(
            "Global shortcut cannot be empty. Enter a combination such as CommandOrControl+Shift+E."
                .to_string(),
        );
    }
    if next.deepgram_api_key.contains(['\n', '\r', ' ']) {
        return Err("The Deepgram API key contains invalid characters.".to_string());
    }
    if next.openai_api_key.contains(['\n', '\r', ' ']) {
        return Err("The OpenAI API key contains invalid characters.".to_string());
    }
    let model = &next.openai_model;
    if model.contains(['\n', '\r']) || model.len() > 100 {
        return Err("The OpenAI model name is not valid.".to_string());
    }

    let previous = state.config_snapshot();
    // Register the shortcut first so an invalid or unavailable combination never gets saved.
    if let Err(err) = crate::hotkey::register(&app, &next.global_shortcut) {
        if previous.global_shortcut != next.global_shortcut {
            let _ = crate::hotkey::register(&app, &previous.global_shortcut);
        }
        return Err(err);
    }
    if let Err(err) = config::save(&app, &next) {
        if previous.global_shortcut != next.global_shortcut {
            let _ = crate::hotkey::register(&app, &previous.global_shortcut);
        }
        return Err(err);
    }

    {
        let mut guard = state
            .config
            .write()
            .map_err(|_| "Configuration is unavailable.".to_string())?;
        *guard = next.clone();
    }
    if let Ok(mut warning) = state.startup_warning.lock() {
        *warning = None;
    }
    if state.status_snapshot().state == SessionPhase::Error {
        // Clear a stale error once settings have been fixed.
        state.set_status(&app, SessionPhase::Idle, None);
    }

    pipeline::apply_overlay_interactive(&app, !next.overlay_click_through);
    if let Some(overlay) = app.get_webview_window("overlay") {
        if let Err(err) = win32::apply_capture_protection(&overlay, next.capture_protection) {
            tracing::warn!("{err}");
        }
    }

    events::emit_config_updated(&app, &next);
    Ok(next)
}

#[tauri::command]
pub async fn list_audio_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    tokio::task::spawn_blocking(audio::list_audio_devices)
        .await
        .map_err(|err| format!("Audio device lookup failed: {err}"))?
}

#[tauri::command]
pub async fn start_recording(app: AppHandle) -> Result<(), String> {
    start_recording_impl(&app).await
}

#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> Result<(), String> {
    stop_recording_impl(&app).await
}

#[tauri::command]
pub fn get_status(state: State<'_, AppState>) -> SessionStatus {
    state.status_snapshot()
}

#[tauri::command]
pub fn get_current_session(state: State<'_, AppState>) -> Option<SessionSnapshot> {
    let mut snapshot = state.session_snapshot()?;
    snapshot.transcript = state.transcript_snapshot();
    snapshot.notes = state.notes_snapshot();
    Some(snapshot)
}

#[tauri::command]
pub fn generate_notes(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let phase = state.status_snapshot().state;
    if matches!(
        phase,
        SessionPhase::Starting | SessionPhase::Recording | SessionPhase::Stopping
    ) {
        return Err("Stop the recording before generating notes.".to_string());
    }

    let cfg = state.config_snapshot();
    let transcript = match state.session_snapshot() {
        Some(_) => state.transcript_snapshot(),
        None => {
            let last = state
                .last_session_id
                .read()
                .ok()
                .and_then(|guard| guard.clone());
            let Some(id) = last else {
                return Err("There is no session to summarize yet.".to_string());
            };
            let parsed = session::parse_session(&id)?;
            let snapshot = SessionSnapshot {
                id: parsed.id.clone(),
                started_at: parsed.started_at,
                transcript: parsed.transcript.clone(),
                notes: parsed.notes.clone(),
            };
            if let Ok(mut guard) = state.session.write() {
                *guard = Some(snapshot.clone());
            }
            if let Ok(mut guard) = state.transcript.write() {
                *guard = snapshot.transcript.clone();
            }
            if let Ok(mut guard) = state.notes.write() {
                *guard = snapshot.notes;
            }
            snapshot.transcript
        }
    };

    llm::notes_prerequisites(&cfg.openai_api_key, &transcript)?;
    let Some(session_id) = state.session_snapshot().map(|s| s.id) else {
        return Err("There is no session to summarize yet.".to_string());
    };
    llm::start_generation(&app, cfg, transcript, Some(session_id));
    Ok(())
}

#[tauri::command]
pub fn get_overlay_interactive(state: State<'_, AppState>) -> bool {
    state.is_interactive()
}

#[tauri::command]
pub fn set_overlay_interactive(app: AppHandle, interactive: bool) {
    pipeline::apply_overlay_interactive(&app, interactive);
}

#[tauri::command]
pub fn show_overlay(app: AppHandle) -> Result<(), String> {
    let cfg = app.state::<AppState>().config_snapshot();
    pipeline::show_overlay(&app, &cfg);
    Ok(())
}

#[tauri::command]
pub fn hide_overlay(app: AppHandle) -> Result<(), String> {
    let overlay = app
        .get_webview_window("overlay")
        .ok_or_else(|| "The overlay window is not available.".to_string())?;
    overlay
        .hide()
        .map_err(|err| format!("Could not hide the overlay: {err}"))
}

#[tauri::command]
pub fn export_current_session(state: State<'_, AppState>) -> Result<String, String> {
    let session = state
        .session_snapshot()
        .ok_or_else(|| "There is no session to export yet.".to_string())?;
    if !session::session_path(&session.id).exists() {
        return Err("The current session file could not be found.".to_string());
    }
    let notes = state.notes_snapshot();
    let override_notes = if notes.trim().is_empty() {
        None
    } else {
        Some(notes.as_str())
    };
    let path = session::export_markdown_with_notes(&session.id, override_notes)?;
    Ok(path.display().to_string())
}

fn open_folder(path: &Path) -> Result<(), String> {
    if !path.exists() {
        std::fs::create_dir_all(path).map_err(|err| format!("Could not create the folder: {err}"))?;
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("explorer.exe")
            .arg(path.as_os_str())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("Could not open the folder in File Explorer: {err}"))
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path.as_os_str())
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("Could not open the folder: {err}"))
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path.as_os_str())
            .spawn()
            .map(|_| ())
            .map_err(|err| format!("Could not open the folder: {err}"))
    }
}

#[tauri::command]
pub fn open_exports_folder() -> Result<(), String> {
    config::ensure_app_dirs()?;
    open_folder(&config::exports_dir())
}

#[tauri::command]
pub fn open_sessions_folder() -> Result<(), String> {
    config::ensure_app_dirs()?;
    open_folder(&config::sessions_dir())
}

#[tauri::command]
pub fn get_app_info(app: AppHandle) -> AppInfo {
    config::app_info(&app)
}

#[tauri::command]
pub fn take_startup_warning(state: State<'_, AppState>) -> Option<String> {
    state
        .startup_warning
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
}

#[tauri::command]
pub async fn quit_app(app: AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    state.quitting.store(true, Ordering::SeqCst);

    let sender = state
        .pipeline_tx
        .lock()
        .ok()
        .and_then(|guard| guard.clone());
    if let Some(sender) = sender {
        let (done_tx, done_rx) = oneshot::channel();
        if sender
            .send(PipelineCommand::Shutdown { done: done_tx })
            .await
            .is_ok()
        {
            let _ = tokio::time::timeout(Duration::from_secs(7), done_rx).await;
        }
    }

    app.exit(0);
    Ok(())
}
