use crate::config::AppConfig;
use crate::events;
use crate::pipeline::PipelineCommand;
use crate::session::TranscriptLine;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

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
}
