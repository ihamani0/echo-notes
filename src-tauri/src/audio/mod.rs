//! System-audio loopback capture. The real implementation is Windows-only (WASAPI);
//! a stub keeps `cargo check` meaningful on other hosts.

pub mod resample;

#[cfg(windows)]
mod capture;
#[cfg(not(windows))]
mod capture_stub;

#[cfg(windows)]
pub use capture::{start_capture, CaptureEvent};
#[cfg(not(windows))]
pub use capture_stub::{start_capture, CaptureEvent};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[cfg(windows)]
pub fn list_audio_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    capture::list_audio_devices()
}

#[cfg(not(windows))]
pub fn list_audio_devices() -> Result<Vec<AudioDeviceInfo>, String> {
    Ok(Vec::new())
}
