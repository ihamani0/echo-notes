use crate::config::AppConfig;
use crate::events;
use crate::ocr::OcrWord;
use crate::pipeline::PipelineCommand;
use crate::session::TranscriptLine;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SessionPhase {
    Idle,
    Starting,
    Recording,
    Stopping,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatus {
    pub state: SessionPhase,
    pub session_id: Option<String>,
    pub started_at: Option<String>,
    pub message: Option<String>,
}

impl Default for SessionStatus {
    fn default() -> Self {
        Self {
            state: SessionPhase::Idle,
            session_id: None,
            started_at: None,
            message: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSnapshot {
    pub id: String,
    pub started_at: String,
    pub transcript: Vec<TranscriptLine>,
    pub notes: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum OverlayMode {
    #[default]
    Notes,
    Screen,
}

impl OverlayMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "notes" => Some(Self::Notes),
            "screen" => Some(Self::Screen),
            _ => None,
        }
    }
}

/// A captured frame plus its recognized text, as delivered to the overlay.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScreenCapture {
    /// `data:image/png;base64,...` full-resolution frame for the overlay.
    pub image: String,
    pub width: u32,
    pub height: u32,
    pub text: String,
    pub lines: Vec<String>,
    pub words: Vec<OcrWord>,
    pub captured_at: String,
}

/// Backend copy of a captured page, including the downscaled image sent to OpenAI.
#[derive(Debug, Clone)]
pub struct ScreenPage {
    pub capture: ScreenCapture,
    pub vision_image: String,
}

/// Overlay geometry and notes-mode interactivity saved when Screen Assist opens.
#[derive(Debug, Clone, Copy)]
pub struct SavedOverlay {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub interactive: bool,
    pub visible: bool,
}

/// Streaming Visual Q&A state mirrored to the overlay.
#[derive(Debug, Clone, Default)]
pub struct QaOutput {
    pub streaming: bool,
    pub text: String,
    pub headline: String,
    pub detail: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenSnapshot {
    pub mode: OverlayMode,
    pub coding: bool,
    pub capture: Option<ScreenCapture>,
    pub page_count: usize,
    pub qa_streaming: bool,
    pub qa_text: String,
    pub qa_headline: String,
    pub qa_detail: String,
    pub qa_error: Option<String>,
}

pub struct AppState {
    pub config: RwLock<AppConfig>,
    pub status: RwLock<SessionStatus>,
    pub transcript: RwLock<Vec<TranscriptLine>>,
    pub partial: RwLock<String>,
    pub notes: RwLock<String>,
    pub session: RwLock<Option<SessionSnapshot>>,
    pub last_session_id: RwLock<Option<String>>,
    pub overlay_interactive: AtomicBool,
    pub quitting: AtomicBool,
    /// Incremented whenever notes generation is reset/restarted; stale tasks check it before writing.
    pub notes_generation: AtomicU64,
    /// Non-fatal startup problem (for example, a global shortcut already taken by another app).
    pub startup_warning: Mutex<Option<String>>,
    pub pipeline_tx: Mutex<Option<mpsc::Sender<PipelineCommand>>>,
    pub http: reqwest::Client,
    /// Serializes Screen Assist mode changes and capture/solve operations.
    pub screen_lock: tokio::sync::Mutex<()>,
    pub overlay_mode: Mutex<OverlayMode>,
    pub saved_overlay: Mutex<Option<SavedOverlay>>,
    pub screen_coding: AtomicBool,
    pub screen_pages: RwLock<Vec<ScreenPage>>,
    /// Accumulated OCR text across the current set of captured pages (newest text kept).
    pub ocr_buffer: Mutex<String>,
    /// Incremented whenever Visual Q&A is restarted/cancelled; stale tasks check it.
    pub qa_generation: AtomicU64,
    pub qa_cancel: Mutex<Option<oneshot::Sender<()>>>,
    pub qa_output: RwLock<QaOutput>,
}

impl AppState {
    pub fn new(config: AppConfig, http: reqwest::Client) -> Self {
        let interactive = !config.overlay_click_through;
        Self {
            config: RwLock::new(config),
            status: RwLock::new(SessionStatus::default()),
            transcript: RwLock::new(Vec::new()),
            partial: RwLock::new(String::new()),
            notes: RwLock::new(String::new()),
            session: RwLock::new(None),
            last_session_id: RwLock::new(None),
            overlay_interactive: AtomicBool::new(interactive),
            quitting: AtomicBool::new(false),
            notes_generation: AtomicU64::new(0),
            startup_warning: Mutex::new(None),
            pipeline_tx: Mutex::new(None),
            http,
            screen_lock: tokio::sync::Mutex::new(()),
            overlay_mode: Mutex::new(OverlayMode::Notes),
            saved_overlay: Mutex::new(None),
            screen_coding: AtomicBool::new(false),
            screen_pages: RwLock::new(Vec::new()),
            ocr_buffer: Mutex::new(String::new()),
            qa_generation: AtomicU64::new(0),
            qa_cancel: Mutex::new(None),
            qa_output: RwLock::new(QaOutput::default()),
        }
    }

    pub fn config_snapshot(&self) -> AppConfig {
        self.config.read().map(|c| c.clone()).unwrap_or_default()
    }

    pub fn status_snapshot(&self) -> SessionStatus {
        self.status.read().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn transcript_snapshot(&self) -> Vec<TranscriptLine> {
        self.transcript.read().map(|t| t.clone()).unwrap_or_default()
    }

    pub fn notes_snapshot(&self) -> String {
        self.notes.read().map(|n| n.clone()).unwrap_or_default()
    }

    pub fn session_snapshot(&self) -> Option<SessionSnapshot> {
        self.session.read().ok().and_then(|s| s.clone())
    }

    pub fn is_interactive(&self) -> bool {
        self.overlay_interactive.load(Ordering::SeqCst)
    }

    pub fn set_interactive_flag(&self, interactive: bool) {
        self.overlay_interactive.store(interactive, Ordering::SeqCst);
    }

    /// Update the in-memory status and broadcast `status:changed`.
    pub fn set_status(&self, app: &AppHandle, phase: SessionPhase, message: Option<String>) {
        let snapshot = self.session_snapshot();
        let status = SessionStatus {
            state: phase,
            session_id: snapshot.as_ref().map(|s| s.id.clone()),
            started_at: snapshot.as_ref().map(|s| s.started_at.clone()),
            message,
        };
        if let Ok(mut guard) = self.status.write() {
            *guard = status.clone();
        }
        let _ = app.emit(events::EVT_STATUS, status);
    }

    /// Keep the session snapshot in sync with the live transcript and notes.
    pub fn sync_session(&self) {
        let transcript = self.transcript_snapshot();
        let notes = self.notes_snapshot();
        if let Ok(mut guard) = self.session.write() {
            if let Some(session) = guard.as_mut() {
                session.transcript = transcript;
                session.notes = notes;
            }
        }
    }

    pub fn overlay_mode(&self) -> OverlayMode {
        self.overlay_mode
            .lock()
            .map(|guard| *guard)
            .unwrap_or(OverlayMode::Notes)
    }

    pub fn set_overlay_mode(&self, mode: OverlayMode) {
        if let Ok(mut guard) = self.overlay_mode.lock() {
            *guard = mode;
        }
    }

    pub fn store_saved_overlay(&self, saved: SavedOverlay) {
        if let Ok(mut guard) = self.saved_overlay.lock() {
            *guard = Some(saved);
        }
    }

    pub fn take_saved_overlay(&self) -> Option<SavedOverlay> {
        self.saved_overlay
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
    }

    /// Keep the saved notes-mode interactivity in sync while Screen Assist is open.
    pub fn update_saved_overlay_interactive(&self, interactive: bool) {
        if let Ok(mut guard) = self.saved_overlay.lock() {
            if let Some(saved) = guard.as_mut() {
                saved.interactive = interactive;
            }
        }
    }

    pub fn screen_coding(&self) -> bool {
        self.screen_coding.load(Ordering::SeqCst)
    }

    pub fn set_screen_coding(&self, coding: bool) {
        self.screen_coding.store(coding, Ordering::SeqCst);
    }

    pub fn screen_pages_snapshot(&self) -> Vec<ScreenPage> {
        self.screen_pages
            .read()
            .map(|pages| pages.clone())
            .unwrap_or_default()
    }

    pub fn set_screen_pages(&self, pages: Vec<ScreenPage>) {
        if let Ok(mut guard) = self.screen_pages.write() {
            *guard = pages;
        }
    }

    pub fn screen_page_count(&self) -> usize {
        self.screen_pages.read().map(|pages| pages.len()).unwrap_or(0)
    }

    pub fn clear_screen_pages(&self) {
        if let Ok(mut pages) = self.screen_pages.write() {
            pages.clear();
        }
    }

    pub fn ocr_buffer_snapshot(&self) -> String {
        self.ocr_buffer
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn set_ocr_buffer(&self, text: String) {
        if let Ok(mut guard) = self.ocr_buffer.lock() {
            *guard = text;
        }
    }

    pub fn clear_ocr_buffer(&self) {
        if let Ok(mut guard) = self.ocr_buffer.lock() {
            guard.clear();
        }
    }

    pub fn qa_output_snapshot(&self) -> QaOutput {
        self.qa_output
            .read()
            .map(|output| output.clone())
            .unwrap_or_default()
    }

    pub fn qa_begin(&self) {
        if let Ok(mut output) = self.qa_output.write() {
            *output = QaOutput {
                streaming: true,
                ..QaOutput::default()
            };
        }
    }

    pub fn qa_append_text(&self, text: &str) {
        if let Ok(mut output) = self.qa_output.write() {
            output.text.push_str(text);
        }
    }

    pub fn qa_complete(&self, headline: &str, detail: &str, error: Option<&str>) {
        if let Ok(mut output) = self.qa_output.write() {
            *output = QaOutput {
                streaming: false,
                text: String::new(),
                headline: headline.to_string(),
                detail: detail.to_string(),
                error: error.map(str::to_string),
            };
        }
    }

    pub fn qa_reset_output(&self) {
        if let Ok(mut output) = self.qa_output.write() {
            *output = QaOutput::default();
        }
    }

    /// Increment the QA generation and signal any in-flight answer to stop.
    pub fn cancel_qa_tasks(&self) {
        self.qa_generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = self.qa_cancel.lock() {
            if let Some(cancel) = guard.take() {
                let _ = cancel.send(());
            }
        }
    }

    /// Clear captured pages, pending QA, and Coding mode for a fresh Screen Assist session.
    pub fn reset_screen_session(&self) {
        self.cancel_qa_tasks();
        self.clear_screen_pages();
        self.clear_ocr_buffer();
        self.screen_coding.store(false, Ordering::SeqCst);
        self.qa_reset_output();
    }

    pub fn screen_snapshot(&self) -> ScreenSnapshot {
        let pages = self.screen_pages_snapshot();
        let qa = self.qa_output_snapshot();
        ScreenSnapshot {
            mode: self.overlay_mode(),
            coding: self.screen_coding(),
            capture: pages.last().map(|page| page.capture.clone()),
            page_count: pages.len(),
            qa_streaming: qa.streaming,
            qa_text: qa.text,
            qa_headline: qa.headline,
            qa_detail: qa.detail,
            qa_error: qa.error,
        }
    }
}
