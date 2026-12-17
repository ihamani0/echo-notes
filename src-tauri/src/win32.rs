//! Windows-specific window helpers (capture protection).
//! Uses direct user32 FFI so there is no version coupling with Tauri's `windows` crate.

pub fn apply_capture_protection(window: &tauri::WebviewWindow, enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::ffi::c_void;

        #[link(name = "user32")]
        extern "system" {
            fn SetWindowDisplayAffinity(hwnd: *mut c_void, affinity: u32) -> i32;
        }

        const WDA_NONE: u32 = 0x0000_0000;
        const WDA_MONITOR: u32 = 0x0000_0001;
        const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;

        let hwnd = window
            .hwnd()
            .map_err(|e| format!("Could not access overlay window handle: {e}"))?;
        let raw = hwnd.0 as *mut c_void;

        let applied = if enabled {
            let excluded = (unsafe { SetWindowDisplayAffinity(raw, WDA_EXCLUDEFROMCAPTURE) }) != 0;
            if excluded {
                true
            } else {
                // Older Windows 10 builds do not support WDA_EXCLUDEFROMCAPTURE; fall back to WDA_MONITOR.
                (unsafe { SetWindowDisplayAffinity(raw, WDA_MONITOR) }) != 0
            }
        } else {
            (unsafe { SetWindowDisplayAffinity(raw, WDA_NONE) }) != 0
        };

        if !applied {
            tracing::warn!(
                "SetWindowDisplayAffinity failed for overlay (enabled={enabled}): {}",
                std::io::Error::last_os_error()
            );
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = (window, enabled);
        Ok(())
    }
}
