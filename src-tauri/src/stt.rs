//! Deepgram live streaming speech-to-text client.
//! Audio is sent as raw binary WebSocket frames (linear16, 16 kHz, mono).

use futures_util::SinkExt;
use serde::Deserialize;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

pub type DeepgramSocket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const DEEPGRAM_URL: &str = "wss://api.deepgram.com/v1/listen?model=nova-3&language=en&smart_format=true&interim_results=true&encoding=linear16&sample_rate=16000&channels=1&punctuate=true&endpointing=300";

/// Open an authenticated Deepgram streaming session.
pub async fn connect(api_key: &str) -> Result<DeepgramSocket, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Deepgram API key is missing. Add it in Settings.".to_string());
    }

    let mut request = DEEPGRAM_URL
        .into_client_request()
        .map_err(|e| format!("Could not build the Deepgram request: {e}"))?;
    let auth = HeaderValue::from_str(&format!("Token {key}"))
        .map_err(|_| "The Deepgram API key contains invalid characters.".to_string())?;
    request.headers_mut().insert("Authorization", auth);

    let connect = connect_async(request);
    let (socket, response) = tokio::time::timeout(Duration::from_secs(12), connect)
        .await
        .map_err(|_| "Timed out while connecting to Deepgram.".to_string())?
        .map_err(|e| format!("Could not connect to Deepgram: {e}"))?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "Deepgram rejected the connection ({status}). Check your API key."
        ));
    }

    Ok(socket)
}

/// Send one raw binary audio frame (i16 little-endian PCM).
pub async fn send_audio(socket: &mut DeepgramSocket, samples: &[i16]) -> Result<(), String> {
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    socket
        .send(Message::Binary(bytes))
        .await
        .map_err(|e| format!("Deepgram connection lost while sending audio: {e}"))
}

/// Send a JSON control message such as KeepAlive or CloseStream.
pub async fn send_json(socket: &mut DeepgramSocket, json: &str) -> Result<(), String> {
    socket
        .send(Message::Text(json.to_string()))
        .await
        .map_err(|e| format!("Deepgram connection lost while sending a control message: {e}"))
}

/// Best-effort CloseStream so Deepgram flushes final results.
pub async fn send_close_stream(socket: &mut DeepgramSocket) {
    let _ = send_json(socket, r#"{"type":"CloseStream"}"#).await;
}

/// Close the WebSocket politely.
pub async fn close(socket: &mut DeepgramSocket) {
    let _ = socket.close(None).await;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeepgramResult {
    pub transcript: String,
    pub is_final: bool,
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(rename = "type")]
    kind: Option<String>,
    channel: Option<Channel>,
    is_final: Option<bool>,
}

#[derive(Deserialize)]
struct Channel {
    alternatives: Option<Vec<Alternative>>,
}

#[derive(Deserialize)]
struct Alternative {
    transcript: Option<String>,
}

/// Parse a Deepgram Results message. Returns `None` for metadata/other messages.
pub fn parse_result(payload: &str) -> Option<DeepgramResult> {
    let envelope: Envelope = serde_json::from_str(payload).ok()?;
    if envelope.kind.as_deref() != Some("Results") {
        return None;
    }
    let transcript = envelope
        .channel?
        .alternatives?
        .into_iter()
        .next()?
        .transcript
        .unwrap_or_default();
    Some(DeepgramResult {
        transcript: transcript.trim().to_string(),
        is_final: envelope.is_final.unwrap_or(false),
    })
}

/// True when the payload is a Deepgram error control message.
pub fn is_error_message(payload: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(payload)
        .ok()
        .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(|t| t == "Error"))
        .unwrap_or(false)
}
