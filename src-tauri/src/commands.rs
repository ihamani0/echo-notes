//! Tauri commands exposed to the React frontends.

use crate::audio::{self, AudioDeviceInfo};
use crate::capture;
use crate::config::{self, AppConfig, AppInfo};
use crate::error::AppError;
use crate::events;
use crate::hover;
use crate::llm;
use crate::pipeline::{self, PipelineCommand};
use crate::session;
use crate::state::{
    AppState, OverlayMode, SavedOverlay, ScreenBounds, ScreenSnapshot, SessionPhase,
    SessionSnapshot, SessionStatus,
};
use crate::vision;
use crate::win32;
use base64::Engine as _;
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, State};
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
    let vision_model = &next.screen.vision_model;
    if vision_model.contains(['\n', '\r']) || vision_model.len() > 100 {
        return Err("The Screen Assist vision model name is not valid.".to_string());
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
    if let Some(screen_overlay) = app.get_webview_window("screen-overlay") {
        let _ = win32::set_noactivate(&screen_overlay);
        if let Err(err) = win32::apply_capture_protection(&screen_overlay, true) {
            tracing::warn!("{err}");
        }
    }
    if state.trim_screen_pages(next.screen.pages_max as usize) {
        emit_pages(&app);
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
// Screen Assist: primary-display capture, Pages, streaming vision answers, and loop
// ---------------------------------------------------------------------------

const SCREEN_OVERLAY_WIDTH: u32 = 360;
const SCREEN_OVERLAY_HEIGHT: u32 = 220;
const SCREEN_OVERLAY_MARGIN: i32 = 24;
const SCREEN_OVERLAY_TOP: i32 = 96;
const PAGE_THUMB_EDGE: u32 = 160;
const PAGE_THUMB_QUALITY: u8 = 60;
const CAPTURE_THUMB_EDGE: u32 = 32;

/// Full-resolution PNG returned by `capture_screen` and `capture_frame_only` (used by Test capture).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureDto {
    pub png_base64: String,
    pub width: u32,
    pub height: u32,
    pub ts: String,
}

fn screen_overlay_window(app: &AppHandle) -> Result<tauri::WebviewWindow, String> {
    app.get_webview_window("screen-overlay")
        .ok_or_else(|| "The Screen Assist window is not available.".to_string())
}

fn emit_pages(app: &AppHandle) {
    let state = app.state::<AppState>();
    events::emit_pages_updated(
        app,
        state.screen_pages_count(),
        &state.screen_page_thumbs_snapshot(),
    );
}

fn emit_screen_reset(app: &AppHandle) {
    events::emit_screen_reset(app);
    events::emit_screen_loop(app, false);
    events::emit_vision_complete(app, "", "", "", None);
    events::emit_capture_frame(app, None);
    emit_pages(app);
}

/// Show the compact Screen Assist card in its click-through resting state, then
/// re-evaluate hover so the card becomes interactive when the cursor is over it.
pub(crate) fn show_screen_overlay(app: &AppHandle) {
    let Ok(window) = screen_overlay_window(app) else {
        return;
    };
    let state = app.state::<AppState>();
    let _ = window.set_ignore_cursor_events(true);
    let _ = window.set_always_on_top(true);
    let _ = win32::set_noactivate(&window);
    let _ = win32::apply_capture_protection(&window, true);
    let _ = window.show();
    state.set_hover_inside(false);
    events::emit_hover_state(app, false);
    hover::sync_rect_from_window(app);
    hover::refresh(app);
}

/// Enter Screen Assist: save the notes overlay geometry, hide it, and reveal the
/// compact `screen-overlay` card on the primary display.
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
    let screen = screen_overlay_window(app)?;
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

    let monitor = screen
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| overlay.primary_monitor().ok().flatten())
        .or_else(|| screen.current_monitor().ok().flatten())
        .ok_or_else(|| "Could not find the primary display for Screen Assist.".to_string())?;
    let monitor_position = *monitor.position();
    let monitor_size = *monitor.size();
    if monitor_size.width == 0 || monitor_size.height == 0 {
        return Err("Could not determine the primary display size for Screen Assist.".to_string());
    }

    let bounds = state.screen_bounds_snapshot().unwrap_or(ScreenBounds {
        x: monitor_position.x + monitor_size.width as i32 - SCREEN_OVERLAY_WIDTH as i32
            - SCREEN_OVERLAY_MARGIN,
        y: monitor_position.y + SCREEN_OVERLAY_TOP,
        width: SCREEN_OVERLAY_WIDTH,
        height: SCREEN_OVERLAY_HEIGHT,
    });
    let width = bounds.width.clamp(240, 800);
    let height = bounds.height.clamp(140, 800);
    // Keep the card inside the primary monitor if the saved bounds are stale.
    let max_x = monitor_position.x + monitor_size.width as i32 - width as i32;
    let max_y = monitor_position.y + monitor_size.height as i32 - height as i32;
    let x = bounds.x.clamp(monitor_position.x, max_x.max(monitor_position.x));
    let y = bounds.y.clamp(monitor_position.y, max_y.max(monitor_position.y));

    // Position the hidden card before switching modes so a geometry failure
    // leaves the notes overlay untouched.
    screen
        .set_size(PhysicalSize::new(width, height))
        .map_err(|err| format!("Could not size the Screen Assist card: {err}"))?;
    screen
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|err| format!("Could not position the Screen Assist card: {err}"))?;

    state.reset_screen_session();
    state.store_saved_overlay(saved);
    state.set_overlay_mode(OverlayMode::Screen);

    let _ = overlay.hide();
    let _ = screen.set_always_on_top(true);
    let _ = win32::set_noactivate(&screen);
    let _ = win32::apply_capture_protection(&screen, true);
    let _ = screen.set_ignore_cursor_events(true);

    win32::spawn_mouse_tracker(app);
    events::emit_overlay_mode(app, OverlayMode::Screen);
    emit_screen_reset(app);
    if show {
        show_screen_overlay(app);
    } else {
        hover::sync_rect_from_window(app);
    }
    Ok(())
}

/// Leave Screen Assist: cancel pending answers, stop the loop and hover hook,
/// hide the compact card, and restore the notes overlay exactly as it was.
fn exit_screen_mode_locked(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.overlay_mode() != OverlayMode::Screen {
        return Ok(());
    }

    if let Ok(screen) = screen_overlay_window(app) {
        if let (Ok(position), Ok(size)) = (screen.outer_position(), screen.outer_size()) {
            state.set_screen_bounds(Some(ScreenBounds {
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
            }));
        }
    }

    win32::stop_mouse_tracker();
    state.reset_screen_session();
    let saved = state.take_saved_overlay();
    let cfg = state.config_snapshot();
    // Switch mode first so interaction updates target the notes overlay again.
    state.set_overlay_mode(OverlayMode::Notes);

    if let Ok(screen) = screen_overlay_window(app) {
        let _ = screen.set_ignore_cursor_events(true);
        let _ = screen.hide();
    }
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
            let _ = win32::set_noactivate(&overlay);
            if let Err(err) = win32::apply_capture_protection(&overlay, cfg.capture_protection) {
                tracing::warn!("{err}");
            }
            pipeline::apply_overlay_interactive(app, saved.interactive);
            if saved.visible {
                let _ = overlay.show();
            }
        } else {
            let _ = win32::set_noactivate(&overlay);
            if let Err(err) = win32::apply_capture_protection(&overlay, cfg.capture_protection) {
                tracing::warn!("{err}");
            }
            pipeline::apply_overlay_interactive(app, !cfg.overlay_click_through);
        }
    }

    events::emit_hover_state(app, false);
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

#[tauri::command]
pub async fn exit_screen_mode(app: AppHandle) -> Result<(), String> {
    screen_exit_impl(&app).await
}

/// Move and resize the compact Screen Assist card, remembering the bounds for
/// the next time Screen Assist opens.
#[tauri::command]
pub async fn set_screen_overlay_bounds(
    app: AppHandle,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    if state.overlay_mode() != OverlayMode::Screen {
        return Err("Open Screen Assist before moving the card.".to_string());
    }
    let window = screen_overlay_window(&app)?;
    let width = width.clamp(240, 800);
    let height = height.clamp(140, 800);
    window
        .set_size(PhysicalSize::new(width, height))
        .map_err(|err| format!("Could not resize the Screen Assist card: {err}"))?;
    window
        .set_position(PhysicalPosition::new(x, y))
        .map_err(|err| format!("Could not position the Screen Assist card: {err}"))?;
    state.set_screen_bounds(Some(ScreenBounds {
        x,
        y,
        width,
        height,
    }));
    hover::sync_rect_from_window(&app);
    hover::refresh(&app);
    Ok(())
}

/// Capture the primary display as a full-resolution PNG (Test capture).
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

struct VisionFrame {
    jpeg: Vec<u8>,
    /// 32×32 PNG data URL for the card header.
    thumb: String,
    /// Small JPEG data URL for the Pages popover.
    page_thumb: String,
    width: u32,
    height: u32,
    hash: u64,
    png: Option<Vec<u8>>,
}

/// Capture the primary display and encode the JPEG sent to the vision model.
/// The compact card excludes itself from capture (WDA_EXCLUDEFROMCAPTURE), and
/// the notes overlay is hidden while Screen Assist is open, so no window is
/// hidden or shown around a capture.
async fn capture_vision_frame(quality: u8, want_png: bool) -> Result<VisionFrame, AppError> {
    tokio::task::spawn_blocking(move || -> Result<VisionFrame, AppError> {
        let frame = capture::capture_primary()?;
        let jpeg = frame.vision_jpeg(capture::VISION_MAX_EDGE, quality)?;
        let thumb = frame.thumbnail_png_data_url(CAPTURE_THUMB_EDGE)?;
        let page_thumb = frame.thumbnail_jpeg_data_url(PAGE_THUMB_EDGE, PAGE_THUMB_QUALITY)?;
        let hash = capture::dhash(&frame);
        let png = if want_png {
            Some(capture::encode_png(&frame)?)
        } else {
            None
        };
        Ok(VisionFrame {
            jpeg,
            thumb,
            page_thumb,
            width: frame.width,
            height: frame.height,
            hash,
            png,
        })
    })
    .await
    .map_err(|err| {
        AppError::message(format!(
            "The screen capture task stopped unexpectedly: {err}"
        ))
    })?
}

/// Remember the capture hash, refresh the header thumbnail, and notify the card.
fn publish_capture(app: &AppHandle, frame: &VisionFrame) {
    let state = app.state::<AppState>();
    state.set_screen_hash(Some(frame.hash));
    state.set_capture_thumb(Some(frame.thumb.clone()));
    events::emit_capture_frame(app, Some(frame.thumb.clone()));
}

/// Append a captured frame to Pages, respecting `pages_max`.
fn push_captured_page(app: &AppHandle, frame: &VisionFrame) -> Result<(), String> {
    let state = app.state::<AppState>();
    let max_pages = state.config_snapshot().screen.pages_max as usize;
    if !state.push_screen_page(frame.jpeg.clone(), frame.page_thumb.clone(), max_pages) {
        return Err(format!(
            "Pages are full ({max_pages}/{max_pages}). Remove a page or reset before adding another."
        ));
    }
    emit_pages(app);
    Ok(())
}

/// Spawn the streaming vision request for the current Pages set.
/// Callers must have cancelled the previous generation and announced `vision:started`.
fn start_vision(app: &AppHandle) {
    let state = app.state::<AppState>();
    let pages = state.screen_pages_snapshot();
    if pages.is_empty() {
        let message = "There are no pages to solve.";
        state.vision_complete("", "", "", Some(message));
        events::emit_vision_complete(app, "", "", "", Some(message));
        return;
    }
    let request = vision::VisionRequest::new(pages);
    let (cancel_tx, cancel_rx) = oneshot::channel();
    state.set_vision_cancel(Some(cancel_tx));
    let generation = state.vision_generation.clone();
    let my_gen = generation.load(Ordering::SeqCst);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = vision::solve(&app, &request, cancel_rx, generation, my_gen).await {
            tracing::warn!("Screen Assist vision request failed: {err}");
        }
    });
}

/// Capture & Solve: clear Pages, capture the primary display as Page 1, and
/// stream a fresh answer.
pub async fn capture_and_solve_impl(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    if state.overlay_mode() != OverlayMode::Screen {
        enter_screen_mode_locked(app, true)?;
    }
    let quality = state.config_snapshot().screen.jpeg_quality;

    state.cancel_vision_tasks();
    state.clear_screen_pages();
    state.vision_begin();
    emit_pages(app);
    events::emit_vision_started(app);

    let frame = match capture_vision_frame(quality, false).await {
        Ok(frame) => frame,
        Err(err) => {
            let message = err.to_string();
            state.vision_complete("", "", "", Some(&message));
            events::emit_vision_complete(app, "", "", "", Some(&message));
            return Err(message);
        }
    };

    publish_capture(app, &frame);
    if let Err(err) = push_captured_page(app, &frame) {
        state.vision_complete("", "", "", Some(&err));
        events::emit_vision_complete(app, "", "", "", Some(&err));
        return Err(err);
    }
    start_vision(app);
    Ok(())
}

/// Add page: capture the primary display and append it to Pages without
/// calling the vision model.
pub async fn add_page_impl(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    if state.overlay_mode() != OverlayMode::Screen {
        enter_screen_mode_locked(app, true)?;
    }
    let cfg = state.config_snapshot();
    let max_pages = cfg.screen.pages_max as usize;
    if state.screen_pages_count() >= max_pages {
        return Err(format!(
            "Pages are full ({max_pages}/{max_pages}). Remove a page or reset before adding another."
        ));
    }
    let frame = capture_vision_frame(cfg.screen.jpeg_quality, false)
        .await
        .map_err(|err| err.to_string())?;
    publish_capture(app, &frame);
    push_captured_page(app, &frame)?;
    Ok(())
}

/// Solve pages: ask the vision model about the Pages currently collected.
pub async fn solve_pages_impl(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    if state.overlay_mode() != OverlayMode::Screen {
        enter_screen_mode_locked(app, true)?;
    }
    if state.screen_pages_count() == 0 {
        let message =
            "There are no pages to solve. Capture & solve, or use Add page first.".to_string();
        state.vision_complete("", "", "", Some(&message));
        events::emit_vision_complete(app, "", "", "", Some(&message));
        return Err(message);
    }
    state.cancel_vision_tasks();
    state.vision_begin();
    events::emit_vision_started(app);
    start_vision(app);
    Ok(())
}

/// Remove one Page from the current set.
pub async fn remove_page_impl(app: &AppHandle, index: usize) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    if !state.remove_screen_page(index) {
        return Err("That page is no longer available.".to_string());
    }
    emit_pages(app);
    if state.screen_pages_count() == 0 {
        state.cancel_vision_tasks();
        state.vision_reset_output();
        events::emit_vision_complete(app, "", "", "", None);
    }
    Ok(())
}

/// Clear Pages and the current answer while keeping the screen loop state.
pub async fn reset_pages_impl(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    state.cancel_vision_tasks();
    state.clear_screen_pages();
    state.set_capture_thumb(None);
    state.clear_screen_hash();
    state.vision_reset_output();
    events::emit_capture_frame(app, None);
    events::emit_vision_complete(app, "", "", "", None);
    emit_pages(app);
    Ok(())
}

/// Capture frame only: refresh the capture preview without adding a Page or
/// calling the vision model. Returns the full-resolution PNG for Test capture.
pub async fn capture_frame_impl(app: &AppHandle) -> Result<CaptureDto, String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    if state.overlay_mode() != OverlayMode::Screen {
        enter_screen_mode_locked(app, true)?;
    }
    let quality = state.config_snapshot().screen.jpeg_quality;
    let frame = capture_vision_frame(quality, true)
        .await
        .map_err(|err| err.to_string())?;
    publish_capture(app, &frame);
    let png = frame.png.unwrap_or_default();
    Ok(CaptureDto {
        png_base64: base64::engine::general_purpose::STANDARD.encode(png),
        width: frame.width,
        height: frame.height,
        ts: chrono::Utc::now().to_rfc3339(),
    })
}

/// One periodic loop pass: capture, dedupe by dhash, refresh the capture preview
/// when the screen changed, and solve the new frame when `auto_solve` is on.
async fn screen_loop_tick(app: &AppHandle, auto_solve: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    if state.overlay_mode() != OverlayMode::Screen {
        return Ok(());
    }
    if auto_solve && state.vision_output_snapshot().streaming {
        return Ok(());
    }
    let cfg = state.config_snapshot();
    let frame = capture_vision_frame(cfg.screen.jpeg_quality, false)
        .await
        .map_err(|err| err.to_string())?;
    let changed = match state.screen_hash_snapshot() {
        Some(previous) => capture::hamming(previous, frame.hash) > cfg.screen.dedupe_threshold,
        None => true,
    };
    if !changed {
        return Ok(());
    }

    publish_capture(app, &frame);
    if !auto_solve {
        return Ok(());
    }

    state.cancel_vision_tasks();
    state.clear_screen_pages();
    state.vision_begin();
    emit_pages(app);
    events::emit_vision_started(app);
    if let Err(err) = push_captured_page(app, &frame) {
        state.vision_complete("", "", "", Some(&err));
        events::emit_vision_complete(app, "", "", "", Some(&err));
        return Err(err);
    }
    start_vision(app);
    Ok(())
}

/// Start the periodic capture/dedupe loop while Screen Assist is open.
/// `fps` defaults to the configured capture rate; `auto_solve` defaults to the
/// configured Auto-solve setting.
pub async fn screen_loop_start_impl(
    app: &AppHandle,
    fps: Option<f64>,
    auto_solve: Option<bool>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.overlay_mode() != OverlayMode::Screen {
        return Err("Open Screen Assist before starting the screen loop.".to_string());
    }
    if state.screen_loop_active() {
        return Ok(());
    }

    let cfg = state.config_snapshot();
    let requested_fps = fps.unwrap_or(cfg.screen.capture_fps);
    let fps = if requested_fps.is_finite() {
        requested_fps.clamp(0.5, 4.0)
    } else {
        cfg.screen.capture_fps.clamp(0.5, 4.0)
    };
    let auto_solve = auto_solve.unwrap_or(cfg.screen.auto_solve);

    let (stop_tx, mut stop_rx) = oneshot::channel();
    state.set_screen_loop_stop(Some(stop_tx));
    let my_gen = state
        .screen_loop_generation
        .fetch_add(1, Ordering::SeqCst)
        + 1;
    state.set_screen_loop_active(true);
    events::emit_screen_loop(app, true);

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let period = Duration::from_millis((1000.0 / fps).round() as u64);
        let mut ticker = tokio::time::interval(period);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = &mut stop_rx => break,
                _ = ticker.tick() => {
                    if app.state::<AppState>().overlay_mode() != OverlayMode::Screen {
                        break;
                    }
                    if let Err(err) = screen_loop_tick(&app, auto_solve).await {
                        tracing::warn!("Screen Assist loop capture failed: {err}");
                    }
                }
            }
        }
        let state = app.state::<AppState>();
        if state.screen_loop_generation.load(Ordering::SeqCst) == my_gen {
            state.set_screen_loop_active(false);
            state.set_screen_loop_stop(None);
            events::emit_screen_loop(&app, false);
        }
    });
    Ok(())
}

/// Stop the periodic screen loop.
pub async fn screen_loop_stop_impl(app: &AppHandle) -> Result<(), String> {
    app.state::<AppState>().stop_screen_loop();
    events::emit_screen_loop(app, false);
    Ok(())
}

/// Toggle the periodic screen loop (hotkey L).
pub async fn screen_loop_toggle_impl(app: &AppHandle) -> Result<bool, String> {
    if app.state::<AppState>().screen_loop_active() {
        screen_loop_stop_impl(app).await?;
        Ok(false)
    } else {
        screen_loop_start_impl(app, None, None).await?;
        Ok(true)
    }
}

/// Clear Pages, the capture preview, the answer, and the screen loop.
pub async fn screen_reset_impl(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _guard = state.screen_lock.lock().await;
    state.reset_screen_session();
    emit_screen_reset(app);
    Ok(())
}

#[tauri::command]
pub async fn capture_and_solve(app: AppHandle) -> Result<(), String> {
    capture_and_solve_impl(&app).await
}

#[tauri::command]
pub async fn capture_frame_only(app: AppHandle) -> Result<CaptureDto, String> {
    capture_frame_impl(&app).await
}

#[tauri::command]
pub async fn add_page(app: AppHandle) -> Result<(), String> {
    add_page_impl(&app).await
}

#[tauri::command]
pub async fn solve_pages(app: AppHandle) -> Result<(), String> {
    solve_pages_impl(&app).await
}

#[tauri::command]
pub async fn reset_pages(app: AppHandle) -> Result<(), String> {
    reset_pages_impl(&app).await
}

#[tauri::command]
pub async fn remove_page(app: AppHandle, index: usize) -> Result<(), String> {
    remove_page_impl(&app, index).await
}

#[tauri::command]
pub async fn start_screen_loop(
    app: AppHandle,
    fps: Option<f64>,
    auto_solve: Option<bool>,
) -> Result<(), String> {
    screen_loop_start_impl(&app, fps, auto_solve).await
}

#[tauri::command]
pub async fn stop_screen_loop(app: AppHandle) -> Result<(), String> {
    screen_loop_stop_impl(&app).await
}

#[tauri::command]
pub async fn toggle_screen_loop(app: AppHandle) -> Result<bool, String> {
    screen_loop_toggle_impl(&app).await
}

#[tauri::command]
pub async fn screen_reset(app: AppHandle) -> Result<(), String> {
    screen_reset_impl(&app).await
}

#[tauri::command]
pub fn get_screen_state(state: State<'_, AppState>) -> ScreenSnapshot {
    state.screen_snapshot()
}
