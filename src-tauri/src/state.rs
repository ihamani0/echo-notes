use crate::config::AppConfig;
use crate::events;
use crate::pipeline::PipelineCommand;
use crate::session::TranscriptLine;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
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

/// A captured frame shown to the overlay. The image is a JPEG data URL.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScreenCapture {
    pub image: String,
    pub width: u32,
    pub height: u32,
    pub captured_at: String,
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

/// Streaming vision answer state mirrored to the overlay.
#[derive(Debug, Clone, Default)]
pub struct VisionOutput {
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
    pub capture: Option<ScreenCapture>,
    pub vision_streaming: bool,
    pub vision_chunk: String,
    pub vision_headline: String,
    pub vision_detail: String,
    pub vision_error: Option<String>,
    pub loop_active: bool,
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
    /// The latest frame shown behind the answer card.
    pub screen_capture: RwLock<Option<ScreenCapture>>,
    /// Difference hash of the latest captured frame, used by the screen loop.
    pub screen_hash: Mutex<Option<u64>>,
    /// Incremented whenever a vision answer is restarted/cancelled; stale tasks check it.
    pub vision_generation: Arc<AtomicU64>,
    pub vision_cancel: Mutex<Option<oneshot::Sender<()>>>,
    pub vision_output: RwLock<VisionOutput>,
    pub screen_loop_active: AtomicBool,
    pub screen_loop_stop: Mutex<Option<oneshot::Sender<()>>>,
    pub screen_loop_generation: AtomicU64,
    pub drag_handle_enabled: AtomicBool,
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
            screen_capture: RwLock::new(None),
            screen_hash: Mutex::new(None),
            vision_generation: Arc::new(AtomicU64::new(0)),
            vision_cancel: Mutex::new(None),
            vision_output: RwLock::new(VisionOutput::default()),
            screen_loop_active: AtomicBool::new(false),
            screen_loop_stop: Mutex::new(None),
            screen_loop_generation: AtomicU64::new(0),
            drag_handle_enabled: AtomicBool::new(false),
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

    pub fn screen_capture_snapshot(&self) -> Option<ScreenCapture> {
        self.screen_capture.read().ok().and_then(|guard| guard.clone())
    }

    pub fn set_screen_capture(&self, capture: Option<ScreenCapture>) {
        if let Ok(mut guard) = self.screen_capture.write() {
            *guard = capture;
        }
    }

    pub fn screen_hash_snapshot(&self) -> Option<u64> {
        self.screen_hash.lock().ok().and_then(|guard| *guard)
    }

    pub fn set_screen_hash(&self, hash: Option<u64>) {
        if let Ok(mut guard) = self.screen_hash.lock() {
            *guard = hash;
        }
    }

    pub fn clear_screen_hash(&self) {
        self.set_screen_hash(None);
    }

    pub fn vision_output_snapshot(&self) -> VisionOutput {
        self.vision_output
            .read()
            .map(|output| output.clone())
            .unwrap_or_default()
    }

    pub fn vision_begin(&self) {
        if let Ok(mut output) = self.vision_output.write() {
            *output = VisionOutput {
                streaming: true,
                ..VisionOutput::default()
            };
        }
    }

    pub fn vision_append_text(&self, text: &str) {
        if let Ok(mut output) = self.vision_output.write() {
            output.text.push_str(text);
        }
    }

    pub fn vision_complete(&self, headline: &str, detail: &str, error: Option<&str>) {
        if let Ok(mut output) = self.vision_output.write() {
            *output = VisionOutput {
                streaming: false,
                text: String::new(),
                headline: headline.to_string(),
                detail: detail.to_string(),
                error: error.map(str::to_string),
            };
        }
    }

    pub fn vision_reset_output(&self) {
        if let Ok(mut output) = self.vision_output.write() {
            *output = VisionOutput::default();
        }
    }

    pub fn set_vision_cancel(&self, sender: Option<oneshot::Sender<()>>) {
        if let Ok(mut guard) = self.vision_cancel.lock() {
            *guard = sender;
        }
    }

    /// Increment the vision generation and signal any in-flight answer to stop.
    pub fn cancel_vision_tasks(&self) {
        self.vision_generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = self.vision_cancel.lock() {
            if let Some(cancel) = guard.take() {
                let _ = cancel.send(());
            }
        }
    }

    pub fn screen_loop_active(&self) -> bool {
        self.screen_loop_active.load(Ordering::SeqCst)
    }

    pub fn set_screen_loop_active(&self, active: bool) {
        self.screen_loop_active.store(active, Ordering::SeqCst);
    }

    pub fn set_screen_loop_stop(&self, sender: Option<oneshot::Sender<()>>) {
        if let Ok(mut guard) = self.screen_loop_stop.lock() {
            *guard = sender;
        }
    }

    /// Stop the screen loop task, if one is running.
    pub fn stop_screen_loop(&self) {
        self.screen_loop_generation.fetch_add(1, Ordering::SeqCst);
        self.set_screen_loop_active(false);
        if let Ok(mut guard) = self.screen_loop_stop.lock() {
            if let Some(stop) = guard.take() {
                let _ = stop.send(());
            }
        }
    }

    pub fn drag_handle_enabled(&self) -> bool {
        self.drag_handle_enabled.load(Ordering::SeqCst)
    }

    pub fn set_drag_handle_enabled(&self, enabled: bool) {
        self.drag_handle_enabled.store(enabled, Ordering::SeqCst);
    }

    /// Clear the captured frame, pending answer, and screen loop for a fresh session.
    pub fn reset_screen_session(&self) {
        self.cancel_vision_tasks();
        self.stop_screen_loop();
        self.set_screen_capture(None);
        self.clear_screen_hash();
        self.vision_reset_output();
        self.set_drag_handle_enabled(false);
    }

    pub fn screen_snapshot(&self) -> ScreenSnapshot {
        let vision = self.vision_output_snapshot();
        ScreenSnapshot {
            mode: self.overlay_mode(),
            capture: self.screen_capture_snapshot(),
            vision_streaming: vision.streaming,
            vision_chunk: vision.text,
            vision_headline: vision.headline,
            vision_detail: vision.detail,
            vision_error: vision.error,
            loop_active: self.screen_loop_active(),
        }
    }
}
