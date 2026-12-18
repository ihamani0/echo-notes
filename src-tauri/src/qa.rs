//! Visual Q&A: stream an answer from OpenAI for captured screen pages.

use crate::config::{AppConfig, DEFAULT_MODEL, DEFAULT_QA_PROMPT};
use crate::error::AppError;
use crate::events;
use crate::llm::{self, open_chat_stream};
use crate::state::{AppState, ScreenPage};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

const CODING_ADDENDUM: &str = "Coding mode is on. When useful, include a complete, runnable code solution in a fenced code block with a language tag, then explain the approach and key details concisely.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QaAnswer {
    pub headline: String,
    pub detail: String,
}

fn strip_outer_fence(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        if let Some(newline) = rest.find('\n') {
            let body = rest[newline + 1..].trim_end();
            if let Some(inner) = body.strip_suffix("```") {
                return inner.trim().to_string();
            }
        }
    }
    trimmed.to_string()
}

/// Split a streamed answer into a short first-line headline and the remaining detail.
pub fn parse_answer(raw: &str) -> QaAnswer {
    let cleaned = strip_outer_fence(raw);
    let lines: Vec<&str> = cleaned.lines().collect();
    let Some(headline_index) = lines.iter().position(|line| !line.trim().is_empty()) else {
        return QaAnswer {
            headline: String::new(),
            detail: String::new(),
        };
    };
    let headline = lines[headline_index].trim().to_string();
    let detail = lines[headline_index + 1..].join("\n").trim().to_string();
    QaAnswer { headline, detail }
}

fn build_system_prompt(base: &str, coding: bool, screen_text: &str) -> String {
    let base = if base.trim().is_empty() {
        DEFAULT_QA_PROMPT
    } else {
        base
    };
    let filled = if base.contains("{{text}}") {
        base.replace("{{text}}", screen_text)
    } else {
        format!("{base}\n\nScreen text:\n{screen_text}")
    };
    if coding {
        format!("{}\n\n{CODING_ADDENDUM}", filled.trim_end())
    } else {
        filled
    }
}

fn build_user_content(pages: &[ScreenPage], screen_text: &str) -> Vec<Value> {
    let mut content = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        content.push(json!({
            "type": "text",
            "text": format!("Screen {} of {}:", index + 1, pages.len())
        }));
        content.push(json!({
            "type": "image_url",
            "image_url": { "url": page.vision_image, "detail": "auto" }
        }));
    }
    content.push(json!({
        "type": "text",
        "text": format!("Screen text:\n{screen_text}")
    }));
    content.push(json!({
        "type": "text",
        "text": "Answer using the captured screen pages above."
    }));
    content
}

fn is_current(app: &AppHandle, generation: u64) -> bool {
    app.state::<AppState>()
        .qa_generation
        .load(Ordering::SeqCst)
        == generation
}

fn fail_qa(app: &AppHandle, generation: u64, message: &str) {
    let state = app.state::<AppState>();
    if !is_current(app, generation) {
        tracing::warn!("stale Screen Assist answer task failed: {message}");
        return;
    }
    state.qa_complete("", "", Some(message));
    if let Ok(mut guard) = state.qa_cancel.lock() {
        guard.take();
    }
    events::emit_qa_complete(app, "", "", Some(message));
}

/// Start a new generation: cancel any in-flight answer, mark streaming, and spawn the task.
pub fn start(app: &AppHandle, cfg: AppConfig, pages: Vec<ScreenPage>, ocr_text: String, coding: bool) {
    let state = app.state::<AppState>();
    let generation = state.qa_generation.fetch_add(1, Ordering::SeqCst) + 1;
    let cancel_rx = {
        let mut guard = match state.qa_cancel.lock() {
            Ok(guard) => guard,
            Err(_) => {
                let message = "Screen Assist could not start the answer. Try again.";
                state.qa_complete("", "", Some(message));
                events::emit_qa_complete(app, "", "", Some(message));
                return;
            }
        };
        if let Some(previous) = guard.take() {
            let _ = previous.send(());
        }
        let (cancel_tx, cancel_rx) = oneshot::channel();
        *guard = Some(cancel_tx);
        cancel_rx
    };
    state.qa_begin();
    events::emit_qa_started(app, pages.len(), coding);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = solve(app, generation, cfg, pages, ocr_text, coding, cancel_rx).await {
            tracing::warn!("Screen Assist answer task ended with an error: {err}");
        }
    });
}

/// Ask OpenAI for an answer grounded in the captured pages and their OCR text.
pub async fn solve(
    app: AppHandle,
    generation: u64,
    cfg: AppConfig,
    pages: Vec<ScreenPage>,
    ocr_text: String,
    coding: bool,
    mut cancel: oneshot::Receiver<()>,
) -> Result<(), AppError> {
    if !is_current(&app, generation) {
        tracing::info!("stale Screen Assist answer task skipped");
        return Ok(());
    }
    if cfg.openai_api_key.trim().is_empty() {
        fail_qa(
            &app,
            generation,
            "Add your OpenAI API key in Settings to use Screen Assist.",
        );
        return Ok(());
    }
    let screen_text: String = ocr_text
        .trim()
        .chars()
        .take(cfg.screen.ocr_buffer_max_chars)
        .collect();
    if screen_text.is_empty() {
        fail_qa(&app, generation, "No readable text was found on the screen.");
        return Ok(());
    }
    if pages.is_empty() {
        fail_qa(
            &app,
            generation,
            "Capture the screen before requesting an answer.",
        );
        return Ok(());
    }

    let system = build_system_prompt(&cfg.screen.qa_prompt, coding, &screen_text);
    let user_content = build_user_content(&pages, &screen_text);
    let model = if cfg.openai_model.trim().is_empty() {
        DEFAULT_MODEL.to_string()
    } else {
        cfg.openai_model.trim().to_string()
    };
    let body = json!({
        "model": model,
        "stream": true,
        "temperature": 0.2,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user_content }
        ]
    });

    let state = app.state::<AppState>();
    let client = state.http.clone();
    let mut stream = match open_chat_stream(&client, &cfg.openai_api_key, &body).await {
        Ok(stream) => stream,
        Err(err) => {
            fail_qa(&app, generation, &err.to_string());
            return Ok(());
        }
    };

    let mut answer = String::new();
    loop {
        let next = tokio::select! {
            _ = &mut cancel => {
                tracing::info!("Screen Assist answer superseded");
                return Ok(());
            }
            result = stream.next_text(
                llm::CHUNK_TIMEOUT_SECS,
                "OpenAI stopped responding while writing the answer.",
                "OpenAI returned an error while writing the answer.",
            ) => result,
        };
        match next {
            Ok(Some(text)) => {
                if !is_current(&app, generation) {
                    tracing::info!("stale Screen Assist answer chunk ignored");
                    return Ok(());
                }
                answer.push_str(&text);
                state.qa_append_text(&text);
                events::emit_qa_chunk(&app, &text);
            }
            Ok(None) => break,
            Err(err) => {
                fail_qa(&app, generation, &err.to_string());
                return Ok(());
            }
        }
    }

    let trimmed = answer.trim();
    if trimmed.is_empty() {
        fail_qa(
            &app,
            generation,
            "OpenAI returned an empty answer. Try again.",
        );
        return Ok(());
    }
    let parsed = parse_answer(trimmed);
    if parsed.headline.is_empty() && parsed.detail.is_empty() {
        fail_qa(
            &app,
            generation,
            "OpenAI returned an empty answer. Try again.",
        );
        return Ok(());
    }
    if !is_current(&app, generation) {
        tracing::info!("stale Screen Assist answer discarded");
        return Ok(());
    }
    state.qa_complete(&parsed.headline, &parsed.detail, None);
    if let Ok(mut guard) = state.qa_cancel.lock() {
        guard.take();
    }
    events::emit_qa_complete(&app, &parsed.headline, &parsed.detail, None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_answer_splits_headline_and_detail() {
        let parsed = parse_answer("Use a hash map\n\nStore counts by value, then return the first key with count one.");
        assert_eq!(parsed.headline, "Use a hash map");
        assert_eq!(
            parsed.detail,
            "Store counts by value, then return the first key with count one."
        );
    }

    #[test]
    fn parse_answer_ignores_leading_and_extra_blank_lines() {
        let parsed = parse_answer("\n\n  Headline  \n\n\nFirst paragraph.\n\nSecond paragraph.\n");
        assert_eq!(parsed.headline, "Headline");
        assert_eq!(parsed.detail, "First paragraph.\n\nSecond paragraph.");
    }

    #[test]
    fn parse_answer_single_line_has_empty_detail() {
        let parsed = parse_answer("Only a headline");
        assert_eq!(parsed.headline, "Only a headline");
        assert_eq!(parsed.detail, "");
    }

    #[test]
    fn parse_answer_strips_outer_code_fence() {
        let raw = "```markdown\nAnswer headline\n\nAnswer detail here.\n```";
        let parsed = parse_answer(raw);
        assert_eq!(parsed.headline, "Answer headline");
        assert_eq!(parsed.detail, "Answer detail here.");
    }

    #[test]
    fn parse_answer_handles_crlf() {
        let parsed = parse_answer("Headline\r\n\r\nDetail line 1\r\nDetail line 2\r\n");
        assert_eq!(parsed.headline, "Headline");
        assert_eq!(parsed.detail, "Detail line 1\nDetail line 2");
    }

    #[test]
    fn parse_answer_empty_input() {
        assert_eq!(
            parse_answer(" \n\n "),
            QaAnswer {
                headline: String::new(),
                detail: String::new()
            }
        );
    }

    #[test]
    fn system_prompt_replaces_text_placeholder_and_adds_coding_mode() {
        let prompt = build_system_prompt("Solve: {{text}}", false, "2+2");
        assert_eq!(prompt, "Solve: 2+2");
        let coding = build_system_prompt("Solve: {{text}}", true, "2+2");
        assert!(coding.starts_with("Solve: 2+2\n\n"));
        assert!(coding.contains("Coding mode is on."));
        let default_prompt = build_system_prompt("  ", false, "abc");
        assert!(default_prompt.contains("Screen text:\nabc"));
        let no_placeholder = build_system_prompt("Answer briefly.", false, "abc");
        assert!(no_placeholder.contains("Screen text:\nabc"));
    }
}
