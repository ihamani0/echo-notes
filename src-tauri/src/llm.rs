//! OpenAI notes generation with server-sent-event streaming.

use crate::config::AppConfig;
use crate::error::AppError;
use crate::events;
use crate::session::{self, TranscriptLine};
use crate::state::AppState;
use serde_json::json;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const OPENAI_URL: &str = "https://api.openai.com/v1/chat/completions";
const MAX_TRANSCRIPT_CHARS: usize = 120_000;
const CONNECT_TIMEOUT_SECS: u64 = 60;
pub(crate) const CHUNK_TIMEOUT_SECS: u64 = 120;

/// An in-progress OpenAI chat completion stream (server-sent events).
pub struct ChatStream {
    response: reqwest::Response,
    buffer: Vec<u8>,
    done: bool,
}

/// Send a streaming chat completion request and validate the HTTP response.
/// Error strings are shared across notes generation and Screen Assist.
pub async fn open_chat_stream(
    client: &reqwest::Client,
    api_key: &str,
    body: &serde_json::Value,
) -> Result<ChatStream, AppError> {
    let request = client
        .post(OPENAI_URL)
        .bearer_auth(api_key.trim())
        .header("Content-Type", "application/json")
        .json(body)
        .send();

    let response = match tokio::time::timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS), request).await
    {
        Ok(Ok(response)) => response,
        Ok(Err(err)) => {
            return Err(AppError::message(format!("Could not reach OpenAI: {err}")));
        }
        Err(_) => {
            return Err(AppError::message(
                "OpenAI did not respond in time. Check your connection and try again.",
            ));
        }
    };

    let status = response.status();
    if !status.is_success() {
        let text = tokio::time::timeout(Duration::from_secs(20), response.text())
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or_default();
        let snippet: String = text.chars().take(300).collect();
        let hint = if status.as_u16() == 401 {
            " Check your OpenAI API key in Settings."
        } else if status.as_u16() == 429 {
            " OpenAI rate limit or quota reached; try again shortly."
        } else {
            ""
        };
        let message = format!("OpenAI request failed ({status}).{hint} {snippet}");
        return Err(AppError::message(message.trim().to_string()));
    }

    Ok(ChatStream {
        response,
        buffer: Vec::new(),
        done: false,
    })
}

impl ChatStream {
    fn drain_lines(&mut self, generic_error: &str) -> Result<String, AppError> {
        let mut collected = String::new();
        while let Some(position) = self.buffer.iter().position(|&byte| byte == b'\n') {
            let mut line_bytes: Vec<u8> = self.buffer.drain(..=position).collect();
            line_bytes.pop(); // trailing '\n'
            if line_bytes.last() == Some(&b'\r') {
                line_bytes.pop();
            }
            let line = String::from_utf8_lossy(&line_bytes);
            let Some(data) = line.strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data.is_empty() {
                continue;
            }
            if data == "[DONE]" {
                self.done = true;
                break;
            }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(data) else {
                continue;
            };
            if let Some(error) = value.get("error") {
                let message = error
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or(generic_error);
                return Err(AppError::message(message.to_string()));
            }
            if let Some(content) = value
                .pointer("/choices/0/delta/content")
                .and_then(|v| v.as_str())
            {
                if !content.is_empty() {
                    collected.push_str(content);
                }
            }
        }
        Ok(collected)
    }

    /// Read until the next text delta (or end of stream).
    /// `timeout_message` and `generic_error` tailor errors to the caller's feature.
    pub async fn next_text(
        &mut self,
        timeout_secs: u64,
        timeout_message: &str,
        generic_error: &str,
    ) -> Result<Option<String>, AppError> {
        if self.done {
            return Ok(None);
        }
        loop {
            let collected = self.drain_lines(generic_error)?;
            if !collected.is_empty() {
                return Ok(Some(collected));
            }
            if self.done {
                return Ok(None);
            }

            let next_chunk =
                tokio::time::timeout(Duration::from_secs(timeout_secs), self.response.chunk()).await;
            match next_chunk {
                Ok(Ok(Some(chunk))) => {
                    // Accumulate raw bytes and only decode complete lines, so multi-byte
                    // UTF-8 characters split across network chunks are never corrupted.
                    self.buffer.extend_from_slice(&chunk);
                }
                Ok(Ok(None)) => {
                    self.done = true;
                    if !self.buffer.is_empty() {
                        self.buffer.push(b'\n');
                    }
                    let collected = self.drain_lines(generic_error)?;
                    return Ok(if collected.is_empty() {
                        None
                    } else {
                        Some(collected)
                    });
                }
                Ok(Err(err)) => {
                    return Err(AppError::message(format!(
                        "OpenAI stream was interrupted: {err}"
                    )));
                }
                Err(_) => {
                    return Err(AppError::message(timeout_message.to_string()));
                }
            }
        }
    }
}

/// Reset the notes panel, announce `notes:started`, and spawn a generation task.
/// Callers validate prerequisites (non-empty transcript and API key) first.
pub fn start_generation(
    app: &AppHandle,
    config: AppConfig,
    transcript: Vec<TranscriptLine>,
    target_session: Option<String>,
) {
    let state = app.state::<AppState>();
    let generation = state.notes_generation.fetch_add(1, Ordering::SeqCst) + 1;
    if let Ok(mut guard) = state.notes.write() {
        guard.clear();
    }
    state.sync_session();
    events::emit_notes_started(app);

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        generate_notes(app, config, transcript, target_session, generation).await;
    });
}

fn is_current(app: &AppHandle, target_session: &Option<String>, generation: u64) -> bool {
    let state = app.state::<AppState>();
    if state.notes_generation.load(Ordering::SeqCst) != generation {
        return false;
    }
    let current = state.session_snapshot().map(|s| s.id);
    current == *target_session
}

fn truncate_chars(text: &mut String, max_chars: usize) {
    if text.len() > max_chars {
        let mut end = max_chars;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("\n[Transcript truncated]");
    }
}

async fn fail(app: &AppHandle, target_session: &Option<String>, generation: u64, message: &str) {
    if is_current(app, target_session, generation) {
        let notes = app.state::<AppState>().notes_snapshot();
        events::emit_notes_complete(app, &notes, Some(message));
        events::emit_error(app, message);
    } else {
        // A newer recording or regeneration replaced this task; stay quiet.
        tracing::warn!("stale notes task failed: {message}");
    }
}

/// Re-write the Markdown export with notes when auto-export is enabled.
fn maybe_auto_export(app: &AppHandle, target_session: &Option<String>, notes: Option<&str>) {
    let Some(id) = target_session else {
        return;
    };
    let state = app.state::<AppState>();
    if !state.config_snapshot().auto_export {
        return;
    }
    if let Err(err) = session::export_markdown_with_notes(id, notes) {
        tracing::warn!("could not auto-export session {id}: {err}");
    }
}

async fn generate_notes(
    app: AppHandle,
    config: AppConfig,
    transcript: Vec<TranscriptLine>,
    target_session: Option<String>,
    generation: u64,
) {
    if transcript.is_empty() {
        if is_current(&app, &target_session, generation) {
            events::emit_notes_complete(&app, "", None);
        }
        return;
    }
    if config.openai_api_key.trim().is_empty() {
        fail(
            &app,
            &target_session,
            generation,
            "Add your OpenAI API key in Settings to generate notes.",
        )
        .await;
        return;
    }

    let state = app.state::<AppState>();
    let client = state.http.clone();
    let model = if config.openai_model.trim().is_empty() {
        crate::config::DEFAULT_MODEL.to_string()
    } else {
        config.openai_model.trim().to_string()
    };
    let mut transcript_text = session::transcript_text(&transcript);
    truncate_chars(&mut transcript_text, MAX_TRANSCRIPT_CHARS);

    let body = json!({
        "model": model,
        "stream": true,
        "temperature": 0.3,
        "messages": [
            { "role": "system", "content": config.notes_prompt },
            { "role": "user", "content": format!("Transcript:\n\n{transcript_text}") }
        ]
    });

    let mut stream = match open_chat_stream(&client, &config.openai_api_key, &body).await {
        Ok(stream) => stream,
        Err(err) => {
            fail(&app, &target_session, generation, &err.to_string()).await;
            return;
        }
    };

    let mut notes = String::new();
    loop {
        let next = stream
            .next_text(
                CHUNK_TIMEOUT_SECS,
                "OpenAI stopped responding while writing notes.",
                "OpenAI returned an error while generating notes.",
            )
            .await;
        match next {
            Ok(Some(content)) => {
                notes.push_str(&content);
                if is_current(&app, &target_session, generation) {
                    if let Ok(mut guard) = state.notes.write() {
                        *guard = notes.clone();
                    }
                    state.sync_session();
                    events::emit_notes_chunk(&app, &content);
                }
            }
            Ok(None) => break,
            Err(err) => {
                fail(&app, &target_session, generation, &err.to_string()).await;
                return;
            }
        }
    }

    let final_notes = notes.trim().to_string();
    if final_notes.is_empty() {
        fail(
            &app,
            &target_session,
            generation,
            "OpenAI returned an empty response. Try generating notes again.",
        )
        .await;
        return;
    }

    if let Some(session_id) = &target_session {
        if let Err(err) = session::append_notes_for(session_id, &final_notes) {
            tracing::warn!("could not append notes to session file: {err}");
        }
    }

    if is_current(&app, &target_session, generation) {
        if let Ok(mut guard) = state.notes.write() {
            *guard = final_notes.clone();
        }
        state.sync_session();
    }

    // Refresh the Markdown export with the finished notes when auto-export is on.
    maybe_auto_export(&app, &target_session, Some(&final_notes));

    if is_current(&app, &target_session, generation) {
        events::emit_notes_complete(&app, &final_notes, None);
    }
}

/// Validate prerequisites before spawning notes generation.
pub fn notes_prerequisites(
    api_key: &str,
    transcript: &[TranscriptLine],
) -> Result<(), String> {
    if transcript.is_empty() {
        return Err("There is no transcript to turn into notes yet.".to_string());
    }
    if api_key.trim().is_empty() {
        return Err("Add your OpenAI API key in Settings to generate notes.".to_string());
    }
    Ok(())
}
