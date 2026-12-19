//! Streaming multimodal vision client for Screen Assist.
//!
//! Captures are encoded as JPEG and sent to the OpenAI chat-completions API
//! with `stream: true`. Text deltas are forwarded to the overlay as they
//! arrive, then split into a short headline and a one-line explanation.

use crate::config::{DEFAULT_VISION_PROMPT, DEFAULT_VISION_DETAIL, DEFAULT_VISION_MAX_TOKENS};
use crate::error::AppError;
use crate::events;
use crate::llm;
use crate::state::AppState;
use base64::Engine as _;
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Manager};

const CHUNK_TIMEOUT_SECS: u64 = 60;
const MAX_HEADLINE_CHARS: usize = 120;
const MAX_DETAIL_CHARS: usize = 600;

/// Default user instruction paired with the configurable system prompt.
pub const DEFAULT_VISION_QUESTION: &str =
    "Answer what this screen is asking. Reply using the required two-line format.";

/// Configuration snapshot for one vision request.
#[derive(Debug, Clone, PartialEq)]
pub struct VisionConfig {
    pub model: String,
    pub detail: String,
    pub max_tokens: u32,
    pub prompt: String,
}

impl Default for VisionConfig {
    fn default() -> Self {
        Self {
            model: crate::config::DEFAULT_VISION_MODEL.to_string(),
            detail: DEFAULT_VISION_DETAIL.to_string(),
            max_tokens: DEFAULT_VISION_MAX_TOKENS,
            prompt: DEFAULT_VISION_PROMPT.to_string(),
        }
    }
}

impl VisionConfig {
    pub fn from_app(config: &crate::config::AppConfig) -> Self {
        let screen = &config.screen;
        Self {
            model: screen.vision_model.clone(),
            detail: screen.vision_detail.clone(),
            max_tokens: screen.max_tokens,
            prompt: if screen.vision_prompt.trim().is_empty() {
                DEFAULT_VISION_PROMPT.to_string()
            } else {
                screen.vision_prompt.clone()
            },
        }
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

/// Split the model's two-line reply into headline and detail.
pub fn split_answer(answer: &str) -> (String, String) {
    let trimmed = answer.trim();
    if trimmed.is_empty() {
        return (
            "N/A".to_string(),
            "No answer was returned.".to_string(),
        );
    }
    let (headline, detail) = match trimmed.split_once('\n') {
        Some((headline, detail)) => (headline.trim(), detail.trim()),
        None => (trimmed, ""),
    };
    let headline = truncate_chars(headline, MAX_HEADLINE_CHARS);
    let detail = truncate_chars(detail, MAX_DETAIL_CHARS);
    if headline.trim().is_empty() {
        ("N/A".to_string(), detail)
    } else {
        (headline, detail)
    }
}

/// Stream an answer for `image_jpeg` and publish it through Screen Assist events.
///
/// `generation` is the shared Screen Assist generation counter. When it no
/// longer equals `my_gen`, a newer request has superseded this one and the
/// result is discarded. `cancel` stops the request when a reset or a new
/// capture arrives.
pub async fn solve(
    app: &AppHandle,
    image_jpeg: &[u8],
    prompt: &str,
    cancel: tokio::sync::oneshot::Receiver<()>,
    generation: Arc<AtomicU64>,
    my_gen: u64,
) -> Result<(), AppError> {
    let state = app.state::<AppState>();
    let cfg = state.config_snapshot();
    let api_key = cfg.openai_api_key.trim().to_string();

    if api_key.is_empty() {
        let message = "Add an OpenAI API key on the General tab to receive Screen Assist answers.";
        state.vision_complete("", "", Some(message));
        events::emit_vision_complete(app, "", "", Some(message));
        return Ok(());
    }

    if image_jpeg.is_empty() {
        let message = "No image data was captured.";
        state.vision_complete("", "", Some(message));
        events::emit_vision_complete(app, "", "", Some(message));
        return Ok(());
    }

    let vision = VisionConfig::from_app(&cfg);
    let base64_image = base64::engine::general_purpose::STANDARD.encode(image_jpeg);
    let image_url = format!("data:image/jpeg;base64,{base64_image}");

    let body = json!({
        "model": vision.model,
        "stream": true,
        "max_tokens": vision.max_tokens,
        "messages": [
            {"role": "system", "content": vision.prompt},
            {"role": "user", "content": [
                {"type": "text", "text": prompt},
                {"type": "image_url", "image_url": {"url": image_url, "detail": vision.detail}}
            ]}
        ]
    });

    let mut stream = match llm::open_chat_stream(&state.http, &api_key, &body).await {
        Ok(stream) => stream,
        Err(err) => {
            if generation.load(Ordering::SeqCst) == my_gen {
                let message = err.to_string();
                state.vision_complete("", "", Some(&message));
                events::emit_vision_complete(app, "", "", Some(&message));
            }
            return Err(err);
        }
    };

    let mut answer = String::new();
    let mut cancel = cancel;

    loop {
        tokio::select! {
            _ = &mut cancel => {
                tracing::debug!("Screen Assist vision request cancelled");
                return Ok(());
            }
            next = stream.next_text(
                CHUNK_TIMEOUT_SECS,
                "OpenAI took too long to answer. Try again.",
                "OpenAI returned an unexpected response.",
            ) => {
                match next {
                    Ok(Some(text)) => {
                        if generation.load(Ordering::SeqCst) != my_gen {
                            return Ok(());
                        }
                        answer.push_str(&text);
                        state.vision_append_text(&text);
                        events::emit_vision_chunk(app, &text);
                    }
                    Ok(None) => break,
                    Err(err) => {
                        if generation.load(Ordering::SeqCst) == my_gen {
                            let message = err.to_string();
                            state.vision_complete("", "", Some(&message));
                            events::emit_vision_complete(app, "", "", Some(&message));
                        }
                        return Err(err);
                    }
                }
            }
        }
    }

    if generation.load(Ordering::SeqCst) != my_gen {
        return Ok(());
    }

    let (headline, detail) = split_answer(&answer);
    state.vision_complete(&headline, &detail, None);
    events::emit_vision_complete(app, &headline, &detail, None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_prompt_requests_two_lines() {
        assert!(!DEFAULT_VISION_PROMPT.is_empty());
        assert!(DEFAULT_VISION_PROMPT.contains("Line 1"));
        assert!(DEFAULT_VISION_PROMPT.contains("Line 2"));
        assert!(DEFAULT_VISION_PROMPT.contains("N/A"));
    }

    #[test]
    fn vision_config_defaults() {
        let cfg = VisionConfig::default();
        assert_eq!(cfg.model, crate::config::DEFAULT_VISION_MODEL);
        assert_eq!(cfg.detail, "low");
        assert_eq!(cfg.max_tokens, 300);
    }

    #[test]
    fn split_answer_reads_headline_and_detail() {
        let (headline, detail) = split_answer("B\nBecause the second option matches.\n");
        assert_eq!(headline, "B");
        assert_eq!(detail, "Because the second option matches.");
    }

    #[test]
    fn split_answer_handles_single_line_and_empty() {
        let (headline, detail) = split_answer("  42  ");
        assert_eq!(headline, "42");
        assert!(detail.is_empty());

        let (headline, detail) = split_answer("   ");
        assert_eq!(headline, "N/A");
        assert!(!detail.is_empty());
    }

    #[test]
    fn split_answer_truncates_long_values() {
        let long = format!("{}\n{}", "a".repeat(400), "b".repeat(2000));
        let (headline, detail) = split_answer(&long);
        assert_eq!(headline.chars().count(), MAX_HEADLINE_CHARS);
        assert_eq!(detail.chars().count(), MAX_DETAIL_CHARS);
    }
}
