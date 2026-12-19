//! Windows-specific window helpers: capture protection and a global cursor
//! tracker used by the Screen Assist answer card.
//!
//! The cursor tracker uses a `WH_MOUSE_LL` hook on a dedicated thread with a
//! message loop. It only reports positions to the overlay, so the card can
//! follow the cursor even while the overlay window is click-through.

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

/// Install the global low-level mouse hook that emits `cursor:pos` events.
/// Safe to call once during setup; later calls are ignored by the OS hook.
#[cfg(windows)]
pub fn start_cursor_tracker(app: &tauri::AppHandle) {
    use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
    use std::sync::OnceLock;

    static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
    static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
    static LAST_X: AtomicI32 = AtomicI32::new(i32::MIN);
    static LAST_Y: AtomicI32 = AtomicI32::new(i32::MIN);

    let _ = APP.set(app.clone());

    std::thread::Builder::new()
        .name("screen-assist-cursor".to_string())
        .spawn(|| {
            use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
            use windows::Win32::UI::WindowsAndMessaging::{
                CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
                UnhookWindowsHookEx, MSLLHOOKSTRUCT, MSG, WH_MOUSE_LL, WM_MOUSEMOVE,
            };

            unsafe extern "system" fn hook_proc(
                code: i32,
                wparam: WPARAM,
                lparam: LPARAM,
            ) -> LRESULT {
                if code >= 0 && wparam.0 == WM_MOUSEMOVE as usize {
                    let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                    let x = info.pt.x;
                    let y = info.pt.y;
                    let now_ms = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|duration| duration.as_millis() as u64)
                        .unwrap_or(0);
                    let last_ms = LAST_TICK_MS.load(Ordering::Relaxed);
                    // Throttle to roughly 60 updates per second.
                    if now_ms.saturating_sub(last_ms) >= 16 {
                        LAST_TICK_MS.store(now_ms, Ordering::Relaxed);
                        let previous_x = LAST_X.swap(x, Ordering::Relaxed);
                        let previous_y = LAST_Y.swap(y, Ordering::Relaxed);
                        if previous_x != x || previous_y != y {
                            if let Some(app) = APP.get() {
                                crate::events::emit_cursor_pos(app, x, y);
                            }
                        }
                    }
                }
                CallNextHookEx(None, code, wparam, lparam)
            }

            let hook = match unsafe {
                SetWindowsHookExW(
                    WH_MOUSE_LL,
                    Some(hook_proc),
                    windows::Win32::Foundation::HINSTANCE(std::ptr::null_mut()),
                    0,
                )
            } {
                Ok(hook) => hook,
                Err(err) => {
                    tracing::warn!("Could not install the Screen Assist cursor hook: {err}");
                    return;
                }
            };

            let mut msg = MSG::default();
            loop {
                let result = unsafe { GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0) };
                if result.0 <= 0 {
                    break;
                }
                unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            let _ = unsafe { UnhookWindowsHookEx(hook) };
        })
        .ok();
}

#[cfg(not(windows))]
pub fn start_cursor_tracker(_app: &tauri::AppHandle) {}
