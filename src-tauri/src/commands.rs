//! Tauri commands exposed to the React frontends.

use crate::audio::{self, AudioDeviceInfo};
use crate::capture::{self, CapturedFrame};
use crate::config::{self, AppConfig, AppInfo};
use crate::error::AppError;
use crate::events;
use crate::llm;
use crate::ocr;
use crate::pipeline::{self, PipelineCommand};
use crate::qa;
use crate::session;
use crate::state::{
    AppState, OverlayMode, SavedOverlay, ScreenCapture, ScreenPage, ScreenSnapshot, SessionPhase,
    SessionSnapshot, SessionStatus,
};
use crate::win32;
use base64::Engine as _;
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, State};
use tokio::sync::oneshot;

const MAX_SCREEN_PAGES: usize = 4;
const OVERLAY_SETTLE: Duration = Duration::from_millis(140);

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
    // Validate and register every shortcut first so an invalid, duplicate, or
    // unavailable combination never gets saved; register_all restores `previous`
    // if any registration fails.
    if let Err(err) = crate::hotkey::register_all(&app, &next, Some(&previous)) {
        return Err(err);
    }
    if let Err(err) = config::save(&app, &next) {
        if let Err(restore_err) = crate::hotkey::register_all(&app, &previous, None) {
            tracing::warn!("Could not restore previous global shortcuts: {restore_err}");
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
    // Screen Assist uses the overlay as its full-display surface; exit it instead.
    if app.state::<AppState>().overlay_mode() == OverlayMode::Screen {
        return Ok(());
    }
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

    crate::hotkey::unregister_all(&app);
    app.exit(0);
    Ok(())
}

// ---------------------------------------------------------------------------
// Screen Assist: primary-display capture, Windows OCR, and Visual Q&A
// ---------------------------------------------------------------------------

/// Full-resolution PNG returned by `capture_screen`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureDto {
    pub png_base64: String,
    pub width: u32,
    pub height: u32,
    pub ts: String,
}

fn emit_screen_reset(app: &AppHandle) {
    events::emit_ocr_result(app, None, 0, "", &[]);
    events::emit_qa_complete(app, "", "", None);
}

fn show_screen_overlay(app: &AppHandle) {
    let cfg = app.state::<AppState>().config_snapshot();
    pipeline::show_overlay(app, &cfg);
}

/// Resize the overlay to the primary monitor's physical bounds and enter Screen
/// Assist. The notes overlay geometry, visibility, and interactivity are saved
/// first so exiting restores them exactly.
fn enter_screen_mode_locked(app: &AppHandle, show: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.overlay_mode() == OverlayMode::Screen {
        if show {
            show_screen_overlay(app);
        }
        return Ok(());
    }

    let overlay = app
        .get_webview_window("overlay")
        .ok_or_else(|| "The overlay window is not available.".to_string())?;
    let saved_position = overlay
        .outer_position()
        .unwrap_or(PhysicalPosition::new(0, 0));
    let saved_size = overlay
        .outer_size()
        .unwrap_or(PhysicalSize::new(480, 600));
    let saved_visible = overlay.is_visible().unwrap_or(false);
    let saved = SavedOverlay {
        x: saved_position.x,
        y: saved_position.y,
        width: saved_size.width,
        height: saved_size.height,
        interactive: state.is_interactive(),
        visible: saved_visible,
    };

    let monitor = overlay
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| overlay.current_monitor().ok().flatten())
        .ok_or_else(|| "Could not find the primary display for Screen Assist.".to_string())?;
    let monitor_position = monitor.position().clone();
    let monitor_size = monitor.size().clone();
    if monitor_size.width == 0 || monitor_size.height == 0 {
        return Err("Could not determine the primary display size for Screen Assist.".to_string());
    }

    // Hide while resizing to avoid a visible jump, and restore the notes geometry
    // if the window cannot take the full-display bounds.
    let _ = overlay.hide();
    let geometry = (|| -> Result<(), String> {
        overlay
            .set_size(PhysicalSize::new(monitor_size.width, monitor_size.height))
            .map_err(|err| format!("Could not resize the overlay for Screen Assist: {err}"))?;
        overlay
            .set_position(PhysicalPosition::new(monitor_position.x, monitor_position.y))
            .map_err(|err| format!("Could not position the overlay for Screen Assist: {err}"))?;
        Ok(())
    })();
    if let Err(err) = geometry {
        let _ = overlay.set_size(PhysicalSize::new(
            saved_size.width.max(1),
            saved_size.height.max(1),
        ));
        let _ = overlay.set_position(PhysicalPosition::new(saved_position.x, saved_position.y));
        if saved_visible {
            let _ = overlay.show();
        }
        return Err(err);
    }

    state.reset_screen_session();
    state.store_saved_overlay(saved);
    state.set_interactive_flag(true);
    state.set_overlay_mode(OverlayMode::Screen);
    let _ = overlay.set_ignore_cursor_events(false);
    let _ = overlay.set_always_on_top(true);
    let cfg = state.config_snapshot();
    if let Err(err) = win32::apply_capture_protection(&overlay, cfg.capture_protection) {
        tracing::warn!("{err}");
    }
    if show {
        show_screen_overlay(app);
    }

    events::emit_overlay_mode(app, OverlayMode::Screen);
    emit_screen_reset(app);
    Ok(())
}

/// Leave Screen Assist: cancel pending answers, clear screen pages, and restore
/// the saved notes overlay bounds, click-through behavior, and visibility.
fn exit_screen_mode_locked(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.overlay_mode() != OverlayMode::Screen {
        return Ok(());
    }

    state.reset_screen_session();
    let saved = state.take_saved_overlay();
    let cfg = state.config_snapshot();
    // Switch mode first so interaction updates target the notes overlay again.
    state.set_overlay_mode(OverlayMode::Notes);

    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.hide();
        if let Some(saved) = saved {
            if let Err(err) = overlay
                .set_size(PhysicalSize::new(saved.width.max(1), saved.height.max(1)))
            {
                tracing::warn!("Could not restore the overlay size: {err}");
            }
            if let Err(err) = overlay.set_position(PhysicalPosition::new(saved.x, saved.y)) {
                tracing::warn!("Could not restore the overlay position: {err}");
            }
            let _ = overlay.set_always_on_top(true);
            if let Err(err) = win32::apply_capture_protection(&overlay, cfg.capture_protection) {
                tracing::warn!("{err}");
            }
            pipeline::apply_overlay_interactive(app, saved.interactive);
            if saved.visible {
                let _ = overlay.show();
            }
        } else {
            if let Err(err) = win32::apply_capture_protection(&overlay, cfg.capture_protection) {
                tracing::warn!("{err}");
            }
            pipeline::apply_overlay_interactive(app, !cfg.overlay_click_through);
        }
    }

    emit_screen_reset(app);
    events::emit_overlay_mode(app, OverlayMode::Notes);
    Ok(())
}

/// Toggle between the notes overlay and Screen Assist (hotkey, tray, settings).
pub async fn screen_toggle_impl(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    if state.overlay_mode() == OverlayMode::Screen {
        exit_screen_mode_locked(app)
    } else {
        enter_screen_mode_locked(app, true)
    }
}

/// Enter Screen Assist with the welcome state (settings tab / command).
pub async fn screen_enter_impl(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    enter_screen_mode_locked(app, true)
}

/// Exit Screen Assist and restore the notes overlay.
pub async fn screen_exit_impl(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    exit_screen_mode_locked(app)
}

/// Switch modes from a string command argument (`notes` or `screen`).
pub async fn set_overlay_mode_impl(app: &AppHandle, mode: OverlayMode) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    match mode {
        OverlayMode::Screen => enter_screen_mode_locked(app, true),
        OverlayMode::Notes => exit_screen_mode_locked(app),
    }
}

#[tauri::command]
pub async fn set_overlay_mode(app: AppHandle, mode: String) -> Result<(), String> {
    let parsed = OverlayMode::parse(&mode)
        .ok_or_else(|| "Unknown overlay mode. Use `notes` or `screen`.".to_string())?;
    set_overlay_mode_impl(&app, parsed).await
}

#[tauri::command]
pub fn get_overlay_mode(state: State<'_, AppState>) -> OverlayMode {
    state.overlay_mode()
}

#[tauri::command]
pub async fn enter_screen_assist(app: AppHandle) -> Result<(), String> {
    screen_enter_impl(&app).await
}

#[tauri::command]
pub async fn exit_screen_assist(app: AppHandle) -> Result<(), String> {
    screen_exit_impl(&app).await
}

/// Capture the primary display as a full-resolution PNG for the overlay backdrop.
#[tauri::command]
pub async fn capture_screen(app: AppHandle) -> Result<CaptureDto, String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    tokio::task::spawn_blocking(|| -> Result<CaptureDto, AppError> {
        let frame = capture::capture_primary()?;
        let png = capture::encode_png(&frame)?;
        Ok(CaptureDto {
            png_base64: base64::engine::general_purpose::STANDARD.encode(png),
            width: frame.width,
            height: frame.height,
            ts: chrono::Utc::now().to_rfc3339(),
        })
    })
    .await
    .map_err(|err| format!("The screen capture task stopped unexpectedly: {err}"))?
    .map_err(String::from)
}

async fn capture_page(language: &str) -> Result<ScreenPage, AppError> {
    let language = language.to_string();
    let (frame, width, height, image, vision_image) = tokio::task::spawn_blocking(
        move || -> Result<(CapturedFrame, u32, u32, String, String), AppError> {
            let frame = capture::capture_primary()?;
            let width = frame.width;
            let height = frame.height;
            let png = capture::encode_png(&frame)?;
            let image = capture::png_data_url(&png);
            let vision_png = frame.vision_png(capture::VISION_MAX_EDGE)?;
            let vision_image = capture::png_data_url(&vision_png);
            Ok((frame, width, height, image, vision_image))
        },
    )
    .await
    .map_err(|err| {
        AppError::message(format!(
            "The screen capture task stopped unexpectedly: {err}"
        ))
    })??;

    let recognized = ocr::recognize(frame, &language).await?;
    Ok(ScreenPage {
        capture: ScreenCapture {
            image,
            width,
            height,
            text: recognized.text,
            lines: recognized.lines,
            words: recognized.words,
            captured_at: chrono::Utc::now().to_rfc3339(),
        },
        vision_image,
    })
}

/// Keep the newest `max_chars` characters of the accumulated OCR text.
fn cap_ocr_newest(text: &str, max_chars: usize) -> String {
    let max_chars = max_chars.max(1);
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    text.chars().skip(count - max_chars).collect()
}

/// Combine OCR text across pages, capped at a character boundary while keeping the newest text.
pub(crate) fn merge_ocr_text(previous: &str, next: &str, max_chars: usize) -> String {
    let combined = match (previous.trim().is_empty(), next.trim().is_empty()) {
        (true, _) => next.to_string(),
        (_, true) => previous.to_string(),
        (false, false) => format!("{}
{}", previous.trim_end(), next.trim_start()),
    };
    cap_ocr_newest(&combined, max_chars)
}

async fn run_screen_capture(app: &AppHandle, append: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let guard = state.screen_lock.lock().await;

    let already_screen = state.overlay_mode() == OverlayMode::Screen;
    if append && already_screen && state.screen_page_count() >= MAX_SCREEN_PAGES {
        return Err(format!(
            "Screen Assist keeps up to {MAX_SCREEN_PAGES} pages. Press Reset to start a new set."
        ));
    }
    let entered_here = !already_screen;
    if entered_here {
        // Enter hidden; the overlay appears once the capture is ready.
        enter_screen_mode_locked(app, false)?;
    }

    // A new Solve/Add page supersedes any answer still streaming while the
    // capture is being prepared; `qa::start` begins the new answer afterwards.
    state.cancel_qa_tasks();
    state.qa_reset_output();

    // Keep the overlay out of its own capture frame.
    if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.hide();
    }
    tokio::time::sleep(OVERLAY_SETTLE).await;

    let language = state.config_snapshot().screen.ocr_language;
    let page = match capture_page(&language).await {
        Ok(page) => page,
        Err(err) => {
            let message = err.to_string();
            if entered_here {
                let _ = exit_screen_mode_locked(app);
            } else {
                show_screen_overlay(app);
            }
            // Emit after any rollback events so the error is the final answer state.
            state.qa_complete("", "", Some(&message));
            events::emit_qa_complete(app, "", "", Some(&message));
            return Ok(());
        }
    };

    let max_chars = state.config_snapshot().screen.ocr_buffer_max_chars.max(1);
    let (pages, latest_capture, ocr_text) = if append {
        let mut pages = state.screen_pages_snapshot();
        if pages.len() >= MAX_SCREEN_PAGES {
            let message = format!(
                "Screen Assist keeps up to {MAX_SCREEN_PAGES} pages. Press Reset to start a new set."
            );
            show_screen_overlay(app);
            state.qa_complete("", "", Some(&message));
            events::emit_qa_complete(app, "", "", Some(&message));
            return Ok(());
        }
        let merged = merge_ocr_text(&state.ocr_buffer_snapshot(), &page.capture.text, max_chars);
        let capture = page.capture.clone();
        pages.push(page);
        (pages, capture, merged)
    } else {
        let merged = merge_ocr_text("", &page.capture.text, max_chars);
        let capture = page.capture.clone();
        (vec![page], capture, merged)
    };

    state.set_screen_pages(pages.clone());
    state.set_ocr_buffer(ocr_text.clone());
    events::emit_ocr_result(
        app,
        Some(latest_capture.clone()),
        pages.len(),
        &ocr_text,
        &latest_capture.words,
    );
    show_screen_overlay(app);

    let cfg = state.config_snapshot();
    let coding = state.screen_coding();
    drop(guard);
    qa::start(app, cfg, pages, ocr_text, coding);
    Ok(())
}

/// Capture the screen, recognize its text, and stream a fresh answer.
#[tauri::command]
pub async fn ocr_and_solve(app: AppHandle, append_ocr: bool) -> Result<(), String> {
    run_screen_capture(&app, append_ocr).await
}

/// Hotkey/tray entry point: single-shot capture + solve.
pub async fn screen_solve_impl(app: &AppHandle) -> Result<(), String> {
    run_screen_capture(app, false).await
}

/// Hotkey/tray entry point: capture and append a page to the current answer context.
pub async fn screen_add_page_impl(app: &AppHandle) -> Result<(), String> {
    run_screen_capture(app, true).await
}

#[tauri::command]
pub async fn screen_solve(app: AppHandle) -> Result<(), String> {
    screen_solve_impl(&app).await
}

#[tauri::command]
pub async fn screen_add_page(app: AppHandle) -> Result<(), String> {
    screen_add_page_impl(&app).await
}

#[tauri::command]
pub fn get_ocr_text(state: State<'_, AppState>) -> String {
    state.ocr_buffer_snapshot()
}

async fn reset_screen_state(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    state.reset_screen_session();
    emit_screen_reset(app);
    Ok(())
}

/// Reset the captured pages, OCR buffer, Coding mode, and pending answer.
#[tauri::command]
pub async fn screen_reset(app: AppHandle) -> Result<(), String> {
    reset_screen_state(&app).await
}

/// Clear the accumulated OCR text and captured pages (Reset button).
#[tauri::command]
pub async fn clear_ocr_buffer(app: AppHandle) -> Result<(), String> {
    reset_screen_state(&app).await
}

#[tauri::command]
pub fn set_screen_coding(state: State<'_, AppState>, coding: bool) -> bool {
    state.set_screen_coding(coding);
    coding
}

#[tauri::command]
pub fn get_screen_state(state: State<'_, AppState>) -> ScreenSnapshot {
    state.screen_snapshot()
}
