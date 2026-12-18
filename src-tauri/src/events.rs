use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::ocr::OcrWord;
use crate::state::{OverlayMode, ScreenCapture};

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
pub const EVT_SCREEN_OCR_RESULT: &str = "ocr:result";
pub const EVT_QA_STARTED: &str = "qa:started";
pub const EVT_QA_CHUNK: &str = "qa:chunk";
pub const EVT_QA_COMPLETE: &str = "qa:complete";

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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrResultPayload {
    pub capture: Option<ScreenCapture>,
    pub page_count: usize,
    /// Accumulated OCR text across the current pages (empty after a reset).
    pub text: String,
    /// Word boxes for the captured frame (empty after a reset).
    pub words: Vec<OcrWord>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QaStartedPayload {
    pub page_count: usize,
    pub coding: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct QaCompletePayload {
    pub headline: String,
    pub detail: String,
    pub error: Option<String>,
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

pub fn emit_ocr_result(
    app: &AppHandle,
    capture: Option<ScreenCapture>,
    page_count: usize,
    text: &str,
    words: &[OcrWord],
) {
    let _ = app.emit(
        EVT_SCREEN_OCR_RESULT,
        OcrResultPayload {
            capture,
            page_count,
            text: text.to_string(),
            words: words.to_vec(),
        },
    );
}

pub fn emit_qa_started(app: &AppHandle, page_count: usize, coding: bool) {
    let _ = app.emit(EVT_QA_STARTED, QaStartedPayload { page_count, coding });
}

pub fn emit_qa_chunk(app: &AppHandle, text: &str) {
    let _ = app.emit(
        EVT_QA_CHUNK,
        TextPayload {
            text: text.to_string(),
        },
    );
}

pub fn emit_qa_complete(app: &AppHandle, headline: &str, detail: &str, error: Option<&str>) {
    let _ = app.emit(
        EVT_QA_COMPLETE,
        QaCompletePayload {
            headline: headline.to_string(),
            detail: detail.to_string(),
            error: error.map(|s| s.to_string()),
        },
    );
}
