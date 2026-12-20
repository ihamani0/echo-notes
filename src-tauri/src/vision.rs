//! Streaming multimodal vision client for Screen Assist.
//!
//! Each Page is a JPEG captured from the primary display and sent to the
//! OpenAI chat-completions API with `stream: true`. A request contains one
//! text block followed by one `image_url` block per Page. Text deltas are
//! forwarded to the card as they arrive, then split into a short headline and
//! a one-line explanation while keeping the full answer text.

use crate::config::{DEFAULT_VISION_DETAIL, DEFAULT_VISION_MAX_TOKENS, DEFAULT_VISION_PROMPT};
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

/// User instruction used when more than one Page is attached.
pub const DEFAULT_MULTI_PAGE_QUESTION: &str =
    "Answer what these screens are asking. Reply using the required two-line format.";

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

/// One vision request: the JPEG bytes of every Page plus the user instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisionRequest {
    pub pages: Vec<Vec<u8>>,
    pub prompt: String,
}

impl VisionRequest {
    pub fn new(pages: Vec<Vec<u8>>) -> Self {
        let prompt = if pages.len() > 1 {
            DEFAULT_MULTI_PAGE_QUESTION
        } else {
            DEFAULT_VISION_QUESTION
        };
        Self {
            pages,
            prompt: prompt.to_string(),
        }
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

/// Build the chat-completions request body: system prompt plus one user message
/// containing a single text block followed by one `image_url` block per Page.
pub fn build_request_body(vision: &VisionConfig, request: &VisionRequest) -> serde_json::Value {
    let mut content = Vec::with_capacity(request.pages.len() + 1);
    content.push(json!({"type": "text", "text": request.prompt}));
    for page in &request.pages {
        let base64_image = base64::engine::general_purpose::STANDARD.encode(page);
        let image_url = format!("data:image/jpeg;base64,{base64_image}");
        content.push(json!({
            "type": "image_url",
            "image_url": {"url": image_url, "detail": vision.detail}
        }));
    }
    json!({
        "model": vision.model,
        "stream": true,
        "max_tokens": vision.max_tokens,
        "messages": [
            {"role": "system", "content": vision.prompt},
            {"role": "user", "content": content}
        ]
    })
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

fn complete_with_error(app: &AppHandle, state: &AppState, message: &str) {
    state.vision_complete("", "", "", Some(message));
    events::emit_vision_complete(app, "", "", "", Some(message));
}

/// Stream an answer for `request` and publish it through Screen Assist events.
///
/// `generation` is the shared Screen Assist generation counter. When it no
/// longer equals `my_gen`, a newer request has superseded this one and the
/// result is discarded. `cancel` stops the request when a reset or a new
/// capture arrives.
pub async fn solve(
    app: &AppHandle,
    request: &VisionRequest,
    cancel: tokio::sync::oneshot::Receiver<()>,
    generation: Arc<AtomicU64>,
    my_gen: u64,
) -> Result<(), AppError> {
    let state = app.state::<AppState>();
    let cfg = state.config_snapshot();
    let api_key = cfg.openai_api_key.trim().to_string();

    if api_key.is_empty() {
        complete_with_error(
            app,
            &state,
            "Add an OpenAI API key on the General tab to receive Screen Assist answers.",
        );
        return Ok(());
    }

    if request.pages.is_empty() || request.pages.iter().any(|page| page.is_empty()) {
        complete_with_error(app, &state, "No image data was captured.");
        return Ok(());
    }

    let vision = VisionConfig::from_app(&cfg);
    let body = build_request_body(&vision, request);

    let mut stream = match llm::open_chat_stream(&state.http, &api_key, &body).await {
        Ok(stream) => stream,
        Err(err) => {
            if generation.load(Ordering::SeqCst) == my_gen {
                complete_with_error(app, &state, &err.to_string());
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
                            complete_with_error(app, &state, &err.to_string());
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
    let full_text = answer.trim().to_string();
    state.vision_complete(&headline, &detail, &full_text, None);
    events::emit_vision_complete(app, &headline, &detail, &full_text, None);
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

    #[test]
    fn request_body_has_one_text_block_then_one_image_per_page() {
        let vision = VisionConfig::default();
        let request = VisionRequest::new(vec![vec![1, 2, 3], vec![4, 5]]);
        assert_eq!(request.prompt, DEFAULT_MULTI_PAGE_QUESTION);
        let body = build_request_body(&vision, &request);
        assert_eq!(body["stream"], true);
        assert_eq!(body["model"], vision.model);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][0]["content"], vision.prompt);
        let content = body["messages"][1]["content"]
            .as_array()
            .expect("user content array");
        assert_eq!(content.len(), 3);
        assert_eq!(content[0]["type"], "text");
        assert_eq!(content[0]["text"], request.prompt);
        let expected_first = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode([1u8, 2, 3])
        );
        let expected_second = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode([4u8, 5])
        );
        assert_eq!(content[1]["type"], "image_url");
        assert_eq!(content[1]["image_url"]["url"], expected_first);
        assert_eq!(content[1]["image_url"]["detail"], vision.detail);
        assert_eq!(content[2]["type"], "image_url");
        assert_eq!(content[2]["image_url"]["url"], expected_second);
    }

    #[test]
    fn single_page_request_uses_single_page_question() {
        let request = VisionRequest::new(vec![vec![9, 8, 7]]);
        assert_eq!(request.prompt, DEFAULT_VISION_QUESTION);
        let body = build_request_body(&VisionConfig::default(), &request);
        let content = body["messages"][1]["content"]
            .as_array()
            .expect("user content array");
        assert_eq!(content.len(), 2);
        assert_eq!(content[0]["type"], "text");
        assert_eq!(content[1]["type"], "image_url");
    }
}
