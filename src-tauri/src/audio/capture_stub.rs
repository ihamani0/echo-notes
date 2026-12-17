//! Non-Windows stub so the crate stays checkable off Windows.
//! Capture is only available in the Windows build.

use super::AudioDeviceInfo;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::mpsc;

#[derive(Debug)]
pub enum CaptureEvent {
    Samples(Vec<i16>),
    Error(String),
}

pub struct CaptureHandle {
    pub stop: Arc<AtomicBool>,
}

pub fn start_capture(
    _device_id: Option<String>,
    _tx: mpsc::Sender<CaptureEvent>,
) -> Result<CaptureHandle, String> {
    Err("Audio capture is only available on Windows in this build.".to_string())
}

pub fn list_audio_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    Ok(Vec::new())
}
