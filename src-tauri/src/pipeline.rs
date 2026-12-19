//! Recording orchestration: WASAPI loopback -> Silero VAD gate -> Deepgram streaming STT.
//! Commands are serialized through one long-lived task so starts/stops cannot race.

use crate::audio::{self, CaptureEvent};
use crate::config::AppConfig;
use crate::events;
use crate::llm;
use crate::session::{self, SessionEnd, SessionRecorder, TranscriptLine};
use crate::state::{AppState, OverlayMode, SessionPhase, SessionSnapshot};
use crate::stt::{self, DeepgramSocket};
use crate::vad::{SileroVad, VadGate};
use crate::win32;
use futures_util::StreamExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tokio::sync::{mpsc, oneshot};
use tokio::time::{sleep_until, Instant};
use tokio_tungstenite::tungstenite::Message;

const MAX_RECONNECT_ATTEMPTS: u32 = 3;
const FINAL_DRAIN_MS: u64 = 1_800;
const ERROR_DRAIN_MS: u64 = 700;

pub enum PipelineCommand {
    Start {
        reply: oneshot::Sender<Result<(), String>>,
    },
    Stop {
        reply: oneshot::Sender<Result<(), String>>,
    },
    Shutdown {
        done: oneshot::Sender<()>,
    },
}

struct Active {
    capture_stop: Arc<AtomicBool>,
    stop_tx: Option<oneshot::Sender<()>>,
    done_rx: oneshot::Receiver<Result<SessionEnd, String>>,
}

/// Spawn the pipeline task and return the command channel that lives in `AppState`.
pub fn spawn(app: AppHandle) -> mpsc::Sender<PipelineCommand> {
    let (tx, rx) = mpsc::channel(8);
    tauri::async_runtime::spawn(async move {
        run(app, rx).await;
    });
    tx
}

async fn run(app: AppHandle, mut rx: mpsc::Receiver<PipelineCommand>) {
    let mut active: Option<Active> = None;

    while let Some(command) = rx.recv().await {
        match command {
            PipelineCommand::Start { reply } => {
                // If the previous recording ended on its own (fatal error), clear it now.
                if let Some(mut previous) = active.take() {
                    match previous.done_rx.try_recv() {
                        Ok(_) => {}
                        Err(oneshot::error::TryRecvError::Empty) => {
                            active = Some(previous);
                            let _ = reply.send(Err(
                                "A recording is already in progress.".to_string()
                            ));
                            continue;
                        }
                        Err(oneshot::error::TryRecvError::Closed) => {}
                    }
                }

                match start_recording(&app).await {
                    Ok(next) => {
                        active = Some(next);
                        let _ = reply.send(Ok(()));
                    }
                    Err(err) => {
                        let _ = reply.send(Err(err));
                    }
                }
            }
            PipelineCommand::Stop { reply } => {
                let Some(current) = active.take() else {
                    let _ = reply.send(Err("No recording is in progress.".to_string()));
                    continue;
                };
                let result = stop_recording(&app, current).await;
                let _ = reply.send(result);
            }
            PipelineCommand::Shutdown { done } => {
                if let Some(current) = active.take() {
                    let _ = stop_recording(&app, current).await;
                }
                let _ = done.send(());
                break;
            }
        }
    }
}

/// Show the overlay and re-apply its runtime settings.
pub fn show_overlay(app: &AppHandle, cfg: &AppConfig) {
    let Some(overlay) = app.get_webview_window("overlay") else {
        return;
    };
    let state = app.state::<AppState>();
    if state.overlay_mode() == OverlayMode::Screen {
        // Screen Assist fills the primary display. A drag in progress keeps the
        // overlay interactive even when click-through is the resting state.
        let ignore_events = !state.is_interactive() && !state.drag_handle_enabled();
        let _ = overlay.set_ignore_cursor_events(ignore_events);
        let _ = overlay.set_always_on_top(true);
        let _ = win32::apply_capture_protection(&overlay, cfg.capture_protection);
        let _ = overlay.show();
        return;
    }
    let interactive = state.is_interactive();
    let _ = overlay.set_ignore_cursor_events(!interactive);
    let _ = overlay.set_always_on_top(true);
    let _ = win32::apply_capture_protection(&overlay, cfg.capture_protection);
    let _ = overlay.show();
}

/// Switch the overlay between click-through and mouse-interactive, then notify the UI.
/// While Screen Assist is open the full-display overlay stays interactive and the
/// choice is remembered for the notes overlay when Screen Assist exits.
pub fn apply_overlay_interactive(app: &AppHandle, interactive: bool) {
    let state = app.state::<AppState>();
    state.set_interactive_flag(interactive);
    if state.overlay_mode() == OverlayMode::Screen {
        state.update_saved_overlay_interactive(interactive);
        if !state.drag_handle_enabled() {
            if let Some(overlay) = app.get_webview_window("overlay") {
                let _ = overlay.set_ignore_cursor_events(!interactive);
            }
        }
    } else if let Some(overlay) = app.get_webview_window("overlay") {
        let _ = overlay.set_ignore_cursor_events(!interactive);
    }
    events::emit_overlay_interactive(app, interactive);
}

async fn start_recording(app: &AppHandle) -> Result<Active, String> {
    let state = app.state::<AppState>();
    let cfg = state.config_snapshot();

    if cfg.deepgram_api_key.trim().is_empty() {
        let message = "Add your Deepgram API key in Settings before recording.".to_string();
        state.set_status(app, SessionPhase::Error, Some(message.clone()));
        return Err(message);
    }

    let recorder = SessionRecorder::create()?;
    let session_id = recorder.id.clone();
    let started_at = recorder.started_at.to_rfc3339();

    {
        if let Ok(mut guard) = state.session.write() {
            *guard = Some(SessionSnapshot {
                id: session_id.clone(),
                started_at: started_at.clone(),
                transcript: Vec::new(),
                notes: String::new(),
            });
        }
        if let Ok(mut guard) = state.transcript.write() {
            guard.clear();
        }
        if let Ok(mut guard) = state.partial.write() {
            guard.clear();
        }
        if let Ok(mut guard) = state.notes.write() {
            guard.clear();
        }
        if let Ok(mut guard) = state.last_session_id.write() {
            *guard = Some(session_id.clone());
        }
        // Invalidate any notes task still streaming from a previous session.
        state.notes_generation.fetch_add(1, Ordering::SeqCst);
    }

    state.set_status(
        app,
        SessionPhase::Starting,
        Some("Connecting to Deepgram…".to_string()),
    );

    let mut ws = match stt::connect(&cfg.deepgram_api_key).await {
        Ok(socket) => socket,
        Err(err) => {
            state.set_status(app, SessionPhase::Error, Some(err.clone()));
            return Err(err);
        }
    };

    state.set_status(
        app,
        SessionPhase::Starting,
        Some("Opening system audio…".to_string()),
    );

    let (audio_tx, audio_rx) = mpsc::channel::<CaptureEvent>(256);
    let device_id = cfg.audio_device_id.clone();
    // Opening the endpoint waits briefly on the capture thread; keep that off the async workers.
    let handle = match tokio::task::spawn_blocking(move || audio::start_capture(device_id, audio_tx))
        .await
    {
        Ok(Ok(handle)) => handle,
        Ok(Err(err)) => {
            stt::close(&mut ws).await;
            state.set_status(app, SessionPhase::Error, Some(err.clone()));
            return Err(err);
        }
        Err(join_err) => {
            stt::close(&mut ws).await;
            let err = format!("The audio capture worker could not start: {join_err}");
            state.set_status(app, SessionPhase::Error, Some(err.clone()));
            return Err(err);
        }
    };
    let capture_stop = handle.stop.clone();

    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let (done_tx, done_rx) = oneshot::channel::<Result<SessionEnd, String>>();

    let task_app = app.clone();
    let task_cfg = cfg.clone();
    let task_capture_stop = capture_stop.clone();
    tauri::async_runtime::spawn(async move {
        let outcome = run_recording(
            task_app.clone(),
            recorder,
            ws,
            audio_rx,
            stop_rx,
            task_cfg,
            task_capture_stop,
        )
        .await;
        if let Err(err) = &outcome {
            let state = task_app.state::<AppState>();
            if state.overlay_mode() != OverlayMode::Screen {
                if let Some(overlay) = task_app.get_webview_window("overlay") {
                    let _ = overlay.hide();
                }
            }
            if let Ok(mut partial) = state.partial.write() {
                partial.clear();
            }
            events::emit_partial(&task_app, "");
            state.set_status(&task_app, SessionPhase::Error, Some(err.clone()));
            events::emit_error(&task_app, err);
        }
        let _ = done_tx.send(outcome);
    });

    state.set_status(app, SessionPhase::Recording, None);
    events::emit_session_started(app, &session_id, &started_at);
    show_overlay(app, &cfg);

    Ok(Active {
        capture_stop,
        stop_tx: Some(stop_tx),
        done_rx,
    })
}

async fn stop_recording(app: &AppHandle, active: Active) -> Result<(), String> {
    let state = app.state::<AppState>();
    state.set_status(
        app,
        SessionPhase::Stopping,
        Some("Finishing transcription…".to_string()),
    );

    active.capture_stop.store(true, Ordering::SeqCst);
    if let Some(stop_tx) = active.stop_tx {
        let _ = stop_tx.send(());
    }

    let outcome = match tokio::time::timeout(Duration::from_secs(8), active.done_rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err("The recording task stopped unexpectedly.".to_string()),
        Err(_) => Err("Timed out while finishing the recording.".to_string()),
    };

    if state.overlay_mode() != OverlayMode::Screen {
        if let Some(overlay) = app.get_webview_window("overlay") {
            let _ = overlay.hide();
        }
    }

    match outcome {
        Ok(end) => {
            let cfg = state.config_snapshot();
            let exported = if cfg.auto_export {
                match session::export_markdown(&end.id) {
                    Ok(path) => Some(path.display().to_string()),
                    Err(err) => {
                        events::emit_error(app, &err);
                        None
                    }
                }
            } else {
                None
            };

            state.set_status(app, SessionPhase::Idle, None);
            events::emit_session_stopped(
                app,
                &end.id,
                &end.path.display().to_string(),
                exported.as_deref(),
            );

            let transcript = state.transcript_snapshot();
            let target_session = Some(end.id.clone());
            if transcript.is_empty() {
                events::emit_notes_complete(app, "", None);
            } else if cfg.openai_api_key.trim().is_empty() {
                events::emit_notes_complete(
                    app,
                    "",
                    Some("Add your OpenAI API key in Settings to generate notes."),
                );
            } else {
                llm::start_generation(app, cfg, transcript, target_session);
            }
            Ok(())
        }
        Err(err) => {
            state.set_status(app, SessionPhase::Error, Some(err.clone()));
            Err(err)
        }
    }
}

async fn reconnect_deepgram(app: &AppHandle, cfg: &AppConfig) -> Result<DeepgramSocket, String> {
    let state = app.state::<AppState>();
    let mut last_error = "Deepgram connection lost.".to_string();
    for attempt in 1..=MAX_RECONNECT_ATTEMPTS {
        state.set_status(
            app,
            SessionPhase::Recording,
            Some(format!(
                "Reconnecting to Deepgram ({attempt}/{MAX_RECONNECT_ATTEMPTS})…"
            )),
        );
        match stt::connect(&cfg.deepgram_api_key).await {
            Ok(socket) => {
                state.set_status(app, SessionPhase::Recording, None);
                return Ok(socket);
            }
            Err(err) => {
                last_error = err;
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
        }
    }
    Err(format!(
        "Lost the Deepgram connection and could not reconnect: {last_error}"
    ))
}

async fn deadline_sleep(deadline: Option<Instant>) {
    match deadline {
        Some(instant) => sleep_until(instant).await,
        None => std::future::pending::<()>().await,
    }
}

async fn send_frames(ws: &mut DeepgramSocket, frames: &[Vec<i16>]) -> Result<(), String> {
    for frame in frames {
        stt::send_audio(ws, frame).await?;
    }
    Ok(())
}

fn level_of(frame: &[i16]) -> f32 {
    if frame.is_empty() {
        return 0.0;
    }
    let sum: f32 = frame
        .iter()
        .map(|&sample| {
            let value = sample as f32 / 32768.0;
            value * value
        })
        .sum();
    let rms = (sum / frame.len() as f32).sqrt();
    (rms * 5.0).clamp(0.0, 1.0)
}

fn clear_partial(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Ok(mut partial) = state.partial.write() {
        partial.clear();
    }
    events::emit_partial(app, "");
}

fn handle_deepgram_text(app: &AppHandle, recorder: &mut SessionRecorder, payload: &str) {
    if stt::is_error_message(payload) {
        tracing::warn!(
            "Deepgram error message: {}",
            payload.chars().take(400).collect::<String>()
        );
        return;
    }
    let Some(result) = stt::parse_result(payload) else {
        return;
    };
    let state = app.state::<AppState>();

    if result.is_final {
        if result.transcript.is_empty() {
            clear_partial(app);
            return;
        }
        let line = TranscriptLine::now(result.transcript);
        if let Err(err) = recorder.append_transcript(&line) {
            tracing::warn!("could not append transcript to session: {err}");
        }
        if let Ok(mut transcript) = state.transcript.write() {
            transcript.push(line.clone());
        }
        if let Ok(mut partial) = state.partial.write() {
            partial.clear();
        }
        state.sync_session();
        events::emit_partial(app, "");
        events::emit_final(app, &line.text, &line.timestamp);
    } else {
        if let Ok(mut partial) = state.partial.write() {
            *partial = result.transcript.clone();
        }
        events::emit_partial(app, &result.transcript);
    }
}

async fn run_recording(
    app: AppHandle,
    mut recorder: SessionRecorder,
    mut ws: DeepgramSocket,
    mut audio_rx: mpsc::Receiver<CaptureEvent>,
    mut stop_rx: oneshot::Receiver<()>,
    cfg: AppConfig,
    capture_stop: Arc<AtomicBool>,
) -> Result<SessionEnd, String> {
    // Load Silero VAD on a blocking worker so the async runtime stays responsive.
    let vad_app = app.clone();
    let mut vad = match tokio::task::spawn_blocking(move || SileroVad::new(&vad_app)).await {
        Ok(Ok(vad)) => Some(vad),
        Ok(Err(err)) => {
            tracing::warn!("VAD unavailable ({err}); streaming all captured audio to Deepgram");
            None
        }
        Err(join_err) => {
            tracing::warn!("VAD worker failed ({join_err}); streaming all captured audio to Deepgram");
            None
        }
    };
    let mut gate = vad.as_ref().map(|_| VadGate::new());

    let mut ws_open = true;
    let mut stopping = false;
    let mut deadline: Option<Instant> = None;
    let mut fatal_error: Option<String> = None;
    let mut to_send: Vec<Vec<i16>> = Vec::with_capacity(32);
    let mut frames_since_level = 0u32;

    let mut keepalive = tokio::time::interval(Duration::from_secs(8));
    keepalive.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    keepalive.tick().await; // consume the immediate first tick

    let begin_stopping = |stopping: &mut bool, deadline: &mut Option<Instant>, ms: u64| {
        *stopping = true;
        *deadline = Some(Instant::now() + Duration::from_millis(ms));
    };

    'outer: loop {
        let mut ws_lost = false;

        tokio::select! {
            _ = &mut stop_rx, if !stopping => {
                capture_stop.store(true, Ordering::SeqCst);
                if ws_open {
                    stt::send_close_stream(&mut ws).await;
                }
                begin_stopping(&mut stopping, &mut deadline, FINAL_DRAIN_MS);
                clear_partial(&app);
            }

            _ = deadline_sleep(deadline), if stopping => {
                break 'outer;
            }

            event = audio_rx.recv() => {
                match event {
                    Some(CaptureEvent::Samples(frame)) => {
                        if stopping {
                            continue;
                        }
                        frames_since_level += 1;
                        if frames_since_level >= 5 {
                            frames_since_level = 0;
                            events::emit_level(&app, level_of(&frame));
                        }
                        if !ws_open {
                            continue;
                        }
                        to_send.clear();
                        if let (Some(vad), Some(gate)) = (vad.as_mut(), gate.as_mut()) {
                            gate.process(vad, &frame, &mut to_send);
                        } else {
                            to_send.push(frame);
                        }
                        if to_send.is_empty() {
                            continue;
                        }
                        if let Err(err) = send_frames(&mut ws, &to_send).await {
                            tracing::warn!("{err}");
                            ws_open = false;
                            ws_lost = true;
                        }
                    }
                    Some(CaptureEvent::Error(err)) => {
                        tracing::warn!("capture error: {err}");
                        fatal_error = Some(err);
                        capture_stop.store(true, Ordering::SeqCst);
                        if ws_open {
                            stt::send_close_stream(&mut ws).await;
                        }
                        begin_stopping(&mut stopping, &mut deadline, ERROR_DRAIN_MS);
                    }
                    None => {
                        if !stopping {
                            fatal_error = Some("Audio capture stopped unexpectedly.".to_string());
                            capture_stop.store(true, Ordering::SeqCst);
                            if ws_open {
                                stt::send_close_stream(&mut ws).await;
                            }
                            begin_stopping(&mut stopping, &mut deadline, ERROR_DRAIN_MS);
                        }
                    }
                }
            }

            message = ws.next(), if ws_open => {
                match message {
                    Some(Ok(Message::Text(text))) => {
                        handle_deepgram_text(&app, &mut recorder, &text);
                    }
                    Some(Ok(Message::Binary(bytes))) => {
                        if let Ok(text) = String::from_utf8(bytes) {
                            handle_deepgram_text(&app, &mut recorder, &text);
                        }
                    }
                    Some(Ok(Message::Close(frame))) => {
                        ws_open = false;
                        if stopping {
                            break 'outer;
                        }
                        let reason = frame.map(|f| f.reason.to_string()).unwrap_or_default();
                        tracing::warn!("Deepgram closed the stream unexpectedly: {reason}");
                        ws_lost = true;
                    }
                    Some(Ok(_)) => {}
                    Some(Err(err)) => {
                        ws_open = false;
                        if stopping {
                            break 'outer;
                        }
                        tracing::warn!("Deepgram socket error: {err}");
                        ws_lost = true;
                    }
                    None => {
                        ws_open = false;
                        if stopping {
                            break 'outer;
                        }
                        tracing::warn!("Deepgram socket ended unexpectedly");
                        ws_lost = true;
                    }
                }
            }

            _ = keepalive.tick(), if ws_open && !stopping => {
                if let Err(err) = stt::send_json(&mut ws, r#"{"type":"KeepAlive"}"#).await {
                    tracing::warn!("{err}");
                    ws_open = false;
                    ws_lost = true;
                }
            }
        }

        if ws_lost && !stopping {
            clear_partial(&app);
            match reconnect_deepgram(&app, &cfg).await {
                Ok(new_ws) => {
                    ws = new_ws;
                    ws_open = true;
                    // Drop audio that queued up while reconnecting so we do not send a stale burst.
                    while audio_rx.try_recv().is_ok() {}
                }
                Err(err) => {
                    fatal_error = Some(err);
                    capture_stop.store(true, Ordering::SeqCst);
                    break 'outer;
                }
            }
        }
    }

    // Make sure the capture thread exits even on paths that did not set the flag.
    capture_stop.store(true, Ordering::SeqCst);
    events::emit_level(&app, 0.0);

    if ws_open && !stopping {
        stt::send_close_stream(&mut ws).await;
    }
    stt::close(&mut ws).await;

    if let Err(err) = recorder.finish() {
        if fatal_error.is_none() {
            fatal_error = Some(err);
        }
    }

    let end = SessionEnd {
        id: recorder.id.clone(),
        path: recorder.path.clone(),
    };

    match fatal_error {
        Some(err) => Err(err),
        None => Ok(end),
    }
}
