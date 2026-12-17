use crate::config;
use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptLine {
    pub text: String,
    pub timestamp: String,
}

impl TranscriptLine {
    pub fn now(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            timestamp: Utc::now().to_rfc3339(),
        }
    }
}

/// Completed recording handed back to the pipeline once the session file is finalized.
#[derive(Debug, Clone)]
pub struct SessionEnd {
    pub id: String,
    pub path: PathBuf,
}

/// Append-only JSONL session writer stored at `~/.echonotes/sessions/{uuid}.jsonl`.
pub struct SessionRecorder {
    pub id: String,
    pub path: PathBuf,
    pub started_at: DateTime<Utc>,
    file: File,
    finished: bool,
}

impl SessionRecorder {
    pub fn create() -> Result<Self, String> {
        let dir = config::sessions_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("Could not create sessions folder: {e}"))?;
        let id = Uuid::new_v4().to_string();
        let path = dir.join(format!("{id}.jsonl"));
        let started_at = Utc::now();
        let mut file = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("Could not create session file: {e}"))?;
        write_line(
            &mut file,
            &serde_json::json!({
                "type": "session",
                "id": id,
                "startedAt": started_at.to_rfc3339(),
            }),
        )?;
        Ok(Self {
            id,
            path,
            started_at,
            file,
            finished: false,
        })
    }

    pub fn append_transcript(&mut self, line: &TranscriptLine) -> Result<(), String> {
        write_line(
            &mut self.file,
            &serde_json::json!({
                "type": "transcript",
                "text": line.text,
                "timestamp": line.timestamp,
            }),
        )
    }

    pub fn finish(&mut self) -> Result<(), String> {
        if self.finished {
            return Ok(());
        }
        write_line(
            &mut self.file,
            &serde_json::json!({
                "type": "end",
                "endedAt": Utc::now().to_rfc3339(),
            }),
        )?;
        let _ = self.file.flush();
        self.finished = true;
        Ok(())
    }
}

fn write_line(file: &mut File, value: &serde_json::Value) -> Result<(), String> {
    let mut line = serde_json::to_string(value).map_err(|e| format!("Could not serialize session record: {e}"))?;
    line.push('\n');
    file.write_all(line.as_bytes())
        .map_err(|e| format!("Could not write session file: {e}"))?;
    file.flush().map_err(|e| format!("Could not flush session file: {e}"))
}

pub fn session_path(id: &str) -> PathBuf {
    config::sessions_dir().join(format!("{id}.jsonl"))
}

/// Append generated notes to an existing session file (the notes task finishes after the recorder is closed).
pub fn append_notes_for(id: &str, markdown: &str) -> Result<(), String> {
    let path = session_path(id);
    let mut file = OpenOptions::new()
        .append(true)
        .open(&path)
        .map_err(|e| format!("Could not open session file for notes: {e}"))?;
    write_line(
        &mut file,
        &serde_json::json!({
            "type": "notes",
            "markdown": markdown,
        }),
    )
}

pub struct ParsedSession {
    pub id: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub transcript: Vec<TranscriptLine>,
    pub notes: String,
}

pub fn parse_session(id: &str) -> Result<ParsedSession, String> {
    let path = session_path(id);
    let content = fs::read_to_string(&path).map_err(|e| format!("Could not read session file: {e}"))?;
    let mut parsed = ParsedSession {
        id: id.to_string(),
        started_at: String::new(),
        ended_at: None,
        transcript: Vec::new(),
        notes: String::new(),
    };
    for line in content.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        match value.get("type").and_then(|t| t.as_str()).unwrap_or_default() {
            "session" => {
                parsed.id = value.get("id").and_then(|v| v.as_str()).unwrap_or(id).to_string();
                parsed.started_at = value.get("startedAt").and_then(|v| v.as_str()).unwrap_or("").to_string();
            }
            "transcript" => {
                let text = value.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let timestamp = value.get("timestamp").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if !text.trim().is_empty() {
                    parsed.transcript.push(TranscriptLine { text, timestamp });
                }
            }
            "notes" => {
                parsed.notes = value.get("markdown").and_then(|v| v.as_str()).unwrap_or("").to_string();
            }
            "end" => {
                parsed.ended_at = value.get("endedAt").and_then(|v| v.as_str()).map(|s| s.to_string());
            }
            _ => {}
        }
    }
    Ok(parsed)
}

fn fmt_local_time(ts: &str) -> String {
    DateTime::parse_from_rfc3339(ts)
        .map(|dt| dt.with_timezone(&Local).format("%H:%M:%S").to_string())
        .unwrap_or_else(|_| "--:--:--".to_string())
}

fn fmt_local_date(ts: &str) -> String {
    DateTime::parse_from_rfc3339(ts)
        .map(|dt| dt.with_timezone(&Local).format("%B %d, %Y at %H:%M").to_string())
        .unwrap_or_else(|_| ts.to_string())
}

fn fmt_duration(start: &str, end: Option<&str>) -> String {
    let Ok(start_dt) = DateTime::parse_from_rfc3339(start) else {
        return "unknown".to_string();
    };
    let Some(end) = end else {
        return "unknown".to_string();
    };
    let Ok(end_dt) = DateTime::parse_from_rfc3339(end) else {
        return "unknown".to_string();
    };
    let secs = (end_dt - start_dt).num_seconds().max(0);
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Write `~/.echonotes/exports/{id}.md` from the JSONL session file.
pub fn export_markdown(id: &str) -> Result<PathBuf, String> {
    export_markdown_with_notes(id, None)
}

/// Like [`export_markdown`], but lets callers pass notes that are still streaming in memory.
pub fn export_markdown_with_notes(id: &str, notes_override: Option<&str>) -> Result<PathBuf, String> {
    let parsed = parse_session(id)?;
    let exports = config::exports_dir();
    fs::create_dir_all(&exports).map_err(|e| format!("Could not create exports folder: {e}"))?;
    let out_path = exports.join(format!("{}.md", parsed.id));

    let mut md = String::new();
    md.push_str("# Echo Notes\n\n");
    if !parsed.started_at.is_empty() {
        md.push_str(&format!("**{}**\n\n", fmt_local_date(&parsed.started_at)));
    }
    md.push_str(&format!("**Session:** `{}`  \n", parsed.id));
    md.push_str(&format!(
        "**Duration:** {}  \n",
        fmt_duration(&parsed.started_at, parsed.ended_at.as_deref())
    ));
    md.push_str("**Source:** system audio (WASAPI loopback)\n\n");

    md.push_str("## Notes\n\n");
    let notes_text = match notes_override {
        Some(override_notes) if !override_notes.trim().is_empty() => override_notes.trim(),
        _ => parsed.notes.trim(),
    };
    if notes_text.is_empty() {
        md.push_str("_No notes were generated for this session._\n");
    } else {
        md.push_str(notes_text);
        md.push('\n');
    }

    md.push_str("\n## Transcript\n\n");
    if parsed.transcript.is_empty() {
        md.push_str("_No speech was transcribed._\n");
    } else {
        for line in &parsed.transcript {
            md.push_str(&format!("- **{}** {}\n", fmt_local_time(&line.timestamp), line.text.trim()));
        }
    }

    fs::write(&out_path, md).map_err(|e| format!("Could not write export file: {e}"))?;
    Ok(out_path)
}

/// Extract raw text for the LLM prompt.
pub fn transcript_text(lines: &[TranscriptLine]) -> String {
    let mut out = String::new();
    for line in lines {
        let text = line.text.trim();
        if text.is_empty() {
            continue;
        }
        let time = fmt_local_time(&line.timestamp);
        out.push_str(&format!("[{time}] {text}\n"));
    }
    out
}
