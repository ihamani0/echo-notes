use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::state::OverlayMode;

pub const EVT_CONFIG_UPDATED: &str = "config:updated";
pub const EVT_OVERLAY_INTERACTIVE: &str = "overlay:interactive";
pub const EVT_OVERLAY_MODE: &str = "overlay:mode";
pub const EVT_STATUS: &str = "status:changed";
pub const EVT_SESSION_STARTED: &str = "session:started";
pub const EVT_SESSION_STOPPED: &str = "session:stopped";
pub const EVT_TRANSCRIPT_PARTIAL: &str = "transcript:partial";
pub const EVT_TRANSCRIPT_FINAL: &str = "transcript:final";
pub const EVT_NOTES_STARTED: &str = "notes:started";
pub const EVT_NOTES_CHUNK: &str = "notes:chunk";
pub const EVT_NOTES_COMPLETE: &str = "notes:complete";
pub const EVT_AUDIO_LEVEL: &str = "audio:level";
pub const EVT_ERROR: &str = "error";
pub const EVT_SCREEN_CAPTURE_FRAME: &str = "capture:frame";
pub const EVT_SCREEN_RESET: &str = "screen:reset";
pub const EVT_SCREEN_LOOP: &str = "screen:loop";
pub const EVT_PAGES_UPDATED: &str = "pages:updated";
pub const EVT_HOVER_STATE: &str = "hover:state";
pub const EVT_VISION_STARTED: &str = "vision:started";
pub const EVT_VISION_CHUNK: &str = "vision:chunk";
pub const EVT_VISION_COMPLETE: &str = "vision:complete";

#[derive(Debug, Clone, Serialize)]
pub struct TextPayload {
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct FinalTranscriptPayload {
    pub text: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct NotesCompletePayload {
    pub notes: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStartedPayload {
    pub id: String,
    pub started_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStoppedPayload {
    pub id: String,
    pub path: String,
    pub exported_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LevelPayload {
    pub level: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct InteractivePayload {
    pub interactive: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorPayload {
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverlayModePayload {
    pub mode: OverlayMode,
}

/// The most recent capture preview, as a 32×32 PNG data URL (`null` when cleared).
#[derive(Debug, Clone, Serialize)]
pub struct CaptureFramePayload {
    pub image: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisionCompletePayload {
    pub headline: String,
    pub detail: String,
    pub full_text: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PagesUpdatedPayload {
    pub count: usize,
    pub thumbs: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HoverStatePayload {
    pub inside: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenLoopPayload {
    pub active: bool,
}

pub fn emit_config_updated(app: &AppHandle, config: &crate::config::AppConfig) {
    let _ = app.emit(EVT_CONFIG_UPDATED, config.clone());
}

pub fn emit_overlay_interactive(app: &AppHandle, interactive: bool) {
    let _ = app.emit(EVT_OVERLAY_INTERACTIVE, InteractivePayload { interactive });
}

pub fn emit_session_started(app: &AppHandle, id: &str, started_at: &str) {
    let _ = app.emit(
        EVT_SESSION_STARTED,
        SessionStartedPayload {
            id: id.to_string(),
            started_at: started_at.to_string(),
        },
    );
}

pub fn emit_session_stopped(app: &AppHandle, id: &str, path: &str, exported_path: Option<&str>) {
    let _ = app.emit(
        EVT_SESSION_STOPPED,
        SessionStoppedPayload {
            id: id.to_string(),
            path: path.to_string(),
            exported_path: exported_path.map(|s| s.to_string()),
        },
    );
}

pub fn emit_partial(app: &AppHandle, text: &str) {
    let _ = app.emit(
        EVT_TRANSCRIPT_PARTIAL,
        TextPayload {
            text: text.to_string(),
        },
    );
}

pub fn emit_final(app: &AppHandle, text: &str, timestamp: &str) {
    let _ = app.emit(
        EVT_TRANSCRIPT_FINAL,
        FinalTranscriptPayload {
            text: text.to_string(),
            timestamp: timestamp.to_string(),
        },
    );
}

pub fn emit_notes_started(app: &AppHandle) {
    let _ = app.emit(EVT_NOTES_STARTED, TextPayload { text: String::new() });
}

pub fn emit_notes_chunk(app: &AppHandle, text: &str) {
    let _ = app.emit(
        EVT_NOTES_CHUNK,
        TextPayload {
            text: text.to_string(),
        },
    );
}

pub fn emit_notes_complete(app: &AppHandle, notes: &str, error: Option<&str>) {
    let _ = app.emit(
        EVT_NOTES_COMPLETE,
        NotesCompletePayload {
            notes: notes.to_string(),
            error: error.map(|s| s.to_string()),
        },
    );
}

pub fn emit_level(app: &AppHandle, level: f32) {
    let _ = app.emit(EVT_AUDIO_LEVEL, LevelPayload { level });
}

pub fn emit_error(app: &AppHandle, message: &str) {
    let _ = app.emit(
        EVT_ERROR,
        ErrorPayload {
            message: message.to_string(),
        },
    );
}

pub fn emit_overlay_mode(app: &AppHandle, mode: OverlayMode) {
    let _ = app.emit(EVT_OVERLAY_MODE, OverlayModePayload { mode });
}

pub fn emit_capture_frame(app: &AppHandle, image: Option<String>) {
    let _ = app.emit(EVT_SCREEN_CAPTURE_FRAME, CaptureFramePayload { image });
}

pub fn emit_screen_reset(app: &AppHandle) {
    let _ = app.emit(EVT_SCREEN_RESET, ());
}

pub fn emit_screen_loop(app: &AppHandle, active: bool) {
    let _ = app.emit(EVT_SCREEN_LOOP, ScreenLoopPayload { active });
}

pub fn emit_pages_updated(app: &AppHandle, count: usize, thumbs: &[String]) {
    let _ = app.emit(
        EVT_PAGES_UPDATED,
        PagesUpdatedPayload {
            count,
            thumbs: thumbs.to_vec(),
        },
    );
}

pub fn emit_hover_state(app: &AppHandle, inside: bool) {
    let _ = app.emit(EVT_HOVER_STATE, HoverStatePayload { inside });
}

pub fn emit_vision_started(app: &AppHandle) {
    let _ = app.emit(EVT_VISION_STARTED, ());
}

pub fn emit_vision_chunk(app: &AppHandle, text: &str) {
    let _ = app.emit(EVT_VISION_CHUNK, text.to_string());
}

pub fn emit_vision_complete(
    app: &AppHandle,
    headline: &str,
    detail: &str,
    full_text: &str,
    error: Option<&str>,
) {
    let _ = app.emit(
        EVT_VISION_COMPLETE,
        VisionCompletePayload {
            headline: headline.to_string(),
            detail: detail.to_string(),
            full_text: full_text.to_string(),
            error: error.map(|s| s.to_string()),
        },
    );
}
