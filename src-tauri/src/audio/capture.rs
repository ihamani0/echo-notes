//! WASAPI loopback capture for the selected render endpoint (or the default output).
//!
//! Captures the endpoint mix format, downmixes/resamples to 16 kHz mono via
//! `StreamConverter`, and emits 20 ms i16 frames. Handles silent packets,
//! default-device changes while recording, and transient reopen failures.

use super::resample::StreamConverter;
use super::AudioDeviceInfo;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tokio::sync::mpsc as tokio_mpsc;
use wasapi::{
    get_default_device, initialize_mta, AudioCaptureClient, AudioClient, DeviceCollection,
    Direction, SampleType, StreamMode,
};

#[derive(Debug)]
pub enum CaptureEvent {
    /// One 20 ms mono 16 kHz i16 frame (320 samples).
    Samples(Vec<i16>),
    /// Fatal capture error after startup.
    Error(String),
}

pub struct CaptureHandle {
    pub stop: Arc<AtomicBool>,
}

enum PassExit {
    Stopped,
    DeviceChanged,
}

struct OpenCapture {
    client: AudioClient,
    capture: AudioCaptureClient,
    event: wasapi::Handle,
    converter: StreamConverter,
    device_id: String,
}

fn werr<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

/// List active render (output) endpoints. Safe to call from a blocking worker thread.
pub fn list_audio_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    initialize_mta()
        .ok()
        .map_err(|e| format!("Could not initialize Windows audio: {e}"))?;
    let collection = DeviceCollection::new(&Direction::Render)
        .map_err(|e| format!("Could not enumerate audio output devices: {e}"))?;
    let default_id = get_default_device(&Direction::Render)
        .ok()
        .and_then(|device| device.get_id().ok());
    let count = collection.get_nbr_devices().map_err(werr)?;
    let mut devices = Vec::new();
    for index in 0..count {
        if let Ok(device) = collection.get_device_at_index(index) {
            let Ok(id) = device.get_id() else { continue };
            let name = device
                .get_friendlyname()
                .unwrap_or_else(|_| format!("Output device {}", index + 1));
            devices.push(AudioDeviceInfo {
                is_default: default_id.as_deref() == Some(id.as_str()),
                id,
                name,
            });
        }
    }
    Ok(devices)
}

/// Start loopback capture. Blocks briefly until the endpoint is streaming so
/// configuration errors are reported to the caller instead of surfacing later.
pub fn start_capture(
    device_id: Option<String>,
    tx: tokio_mpsc::Sender<CaptureEvent>,
) -> Result<CaptureHandle, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);

    thread::Builder::new()
        .name("echo-capture".to_string())
        .spawn(move || capture_thread(device_id, tx, stop_thread, ready_tx))
        .map_err(|e| format!("Could not start the audio capture thread: {e}"))?;

    match ready_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(CaptureHandle { stop }),
        Ok(Err(err)) => {
            stop.store(true, Ordering::SeqCst);
            Err(err)
        }
        Err(RecvTimeoutError::Timeout) => {
            stop.store(true, Ordering::SeqCst);
            Err("Timed out while opening the audio output device.".to_string())
        }
        Err(RecvTimeoutError::Disconnected) => {
            stop.store(true, Ordering::SeqCst);
            Err("The audio capture thread stopped before opening the device.".to_string())
        }
    }
}

fn capture_thread(
    device_id: Option<String>,
    tx: tokio_mpsc::Sender<CaptureEvent>,
    stop: Arc<AtomicBool>,
    ready: mpsc::SyncSender<Result<(), String>>,
) {
    if let Err(err) = initialize_mta().ok() {
        let _ = ready.send(Err(format!("Could not initialize Windows audio: {err}")));
        return;
    }

    let mut first = true;
    let mut consecutive_open_failures: u32 = 0;

    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }

        match open_capture(device_id.as_deref()) {
            Ok(mut opened) => {
                consecutive_open_failures = 0;
                if first {
                    first = false;
                    if ready.send(Ok(())).is_err() {
                        break;
                    }
                }

                match pump_capture(&mut opened, device_id.as_deref(), &tx, &stop) {
                    Ok(PassExit::Stopped) => break,
                    Ok(PassExit::DeviceChanged) => {
                        tracing::info!("default output device changed; reopening loopback capture");
                        continue;
                    }
                    Err(err) => {
                        // Transient errors on the default device are retried briefly.
                        if device_id.is_none() && consecutive_open_failures < 3 {
                            consecutive_open_failures += 1;
                            thread::sleep(Duration::from_millis(400));
                            continue;
                        }
                        let _ = tx.blocking_send(CaptureEvent::Error(err));
                        break;
                    }
                }
            }
            Err(err) => {
                if first {
                    let _ = ready.send(Err(err));
                    break;
                }
                consecutive_open_failures += 1;
                if device_id.is_none() && consecutive_open_failures <= 3 && !stop.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(400));
                    continue;
                }
                let _ = tx.blocking_send(CaptureEvent::Error(err));
                break;
            }
        }
    }
    tracing::debug!("audio capture thread exiting");
}

fn open_capture(selected_id: Option<&str>) -> Result<OpenCapture, String> {
    let device = match selected_id {
        Some(wanted) => {
            let collection = DeviceCollection::new(&Direction::Render)
                .map_err(|e| format!("Could not enumerate audio output devices: {e}"))?;
            let count = collection.get_nbr_devices().map_err(werr)?;
            let mut found = None;
            for index in 0..count {
                if let Ok(candidate) = collection.get_device_at_index(index) {
                    if candidate.get_id().map(|id| id == wanted).unwrap_or(false) {
                        found = Some(candidate);
                        break;
                    }
                }
            }
            found.ok_or_else(|| {
                "The selected output device is no longer available. Pick another device in the Audio tab."
                    .to_string()
            })?
        }
        None => get_default_device(&Direction::Render)
            .map_err(|e| format!("No audio output device is available: {e}"))?,
    };

    let device_id = device.get_id().unwrap_or_default();
    let mut client = device.get_iaudioclient().map_err(werr)?;

    // Loopback shared mode must be opened with the endpoint mix format; we convert ourselves.
    let format = client.get_mixformat().map_err(werr)?;
    let (_, min_period) = client.get_device_period().map_err(werr)?;
    let buffer_duration = if min_period > 0 { min_period } else { 0 };
    let mode = StreamMode::EventsShared {
        autoconvert: false,
        buffer_duration_hns: buffer_duration,
    };

    client
        .initialize_client(&format, &Direction::Capture, &mode)
        .map_err(|e| {
            format!("Could not open system audio for loopback capture on this output device: {e}")
        })?;

    let event = client.set_get_eventhandle().map_err(werr)?;
    let capture = client.get_audiocaptureclient().map_err(werr)?;

    let is_float = matches!(format.get_subformat().map_err(werr)?, SampleType::Float);
    let converter = StreamConverter::new(
        format.get_samplespersec(),
        format.get_nchannels(),
        is_float,
        format.get_bitspersample(),
        format.get_blockalign() as u16,
    )?;

    client.start_stream().map_err(werr)?;

    Ok(OpenCapture {
        client,
        capture,
        event,
        converter,
        device_id,
    })
}

fn pump_capture(
    opened: &mut OpenCapture,
    selected_id: Option<&str>,
    tx: &tokio_mpsc::Sender<CaptureEvent>,
    stop: &AtomicBool,
) -> Result<PassExit, String> {
    let OpenCapture {
        client,
        capture,
        event,
        converter,
        device_id,
    } = opened;

    let result = (|| -> Result<PassExit, String> {
        let block_align = converter.block_align();
        let mut waits_since_device_check: u32 = 0;
        let mut last_device_check = Instant::now();

        loop {
            if stop.load(Ordering::SeqCst) {
                return Ok(PassExit::Stopped);
            }

            // Drain every packet currently available.
            loop {
                if stop.load(Ordering::SeqCst) {
                    return Ok(PassExit::Stopped);
                }
                let pending = capture.get_next_packet_size().map_err(werr)?;
                let Some(frames) = pending else { break };
                if frames == 0 {
                    break;
                }
                let frames = frames as usize;
                let byte_count = frames
                    .checked_mul(block_align)
                    .ok_or_else(|| "Audio packet size overflow.".to_string())?;
                let mut buffer = vec![0u8; byte_count];
                let (frames_read, info) = capture.read_from_device(&mut buffer).map_err(werr)?;
                if frames_read == 0 {
                    break;
                }
                let frames_read = frames_read as usize;
                if info.flags.silent {
                    converter.push_silence(frames_read)?;
                } else {
                    converter.push_bytes(&buffer[..frames_read * block_align])?;
                }
                for frame in converter.take_frames() {
                    if tx.blocking_send(CaptureEvent::Samples(frame)).is_err() {
                        return Ok(PassExit::Stopped);
                    }
                }
            }

            // Event-driven wait; 50 ms timeout keeps stop/device checks responsive.
            let _ = event.wait_for_event(50);
            waits_since_device_check += 1;

            if selected_id.is_none()
                && (waits_since_device_check >= 40 || last_device_check.elapsed() >= Duration::from_secs(2))
            {
                waits_since_device_check = 0;
                last_device_check = Instant::now();
                if let Ok(default_device) = get_default_device(&Direction::Render) {
                    if let Ok(current_default) = default_device.get_id() {
                        if current_default != *device_id {
                            return Ok(PassExit::DeviceChanged);
                        }
                    }
                }
            }
        }
    })();

    // Always stop the WASAPI stream before returning.
    let _ = client.stop_stream();
    result
}
