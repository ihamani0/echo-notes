//! Windows-specific window helpers: capture protection, no-activate overlay
//! styling, and the global mouse hook that drives hover-to-interact.
//!
//! The mouse hook uses `WH_MOUSE_LL` on a dedicated thread with a message loop.
//! It runs only while Screen Assist is open, throttles cursor updates to ~30 Hz,
//! and forwards the cursor position plus left-button state to `hover`, which
//! toggles click-through on the compact card only when hover changes.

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

/// Prevent an overlay window from taking keyboard focus or becoming active when clicked.
pub fn set_noactivate(window: &tauri::WebviewWindow) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE,
        };

        let hwnd = window
            .hwnd()
            .map_err(|e| format!("Could not access overlay window handle: {e}"))?;
        let raw = HWND(hwnd.0);
        unsafe {
            let current = GetWindowLongPtrW(raw, GWL_EXSTYLE);
            let next = current | WS_EX_NOACTIVATE.0 as isize;
            if next != current {
                SetWindowLongPtrW(raw, GWL_EXSTYLE, next);
            }
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        let _ = window;
        Ok(())
    }
}

/// Current cursor position in physical screen pixels.
#[cfg(windows)]
pub fn cursor_position() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut point = POINT::default();
    if unsafe { GetCursorPos(&mut point) }.is_ok() {
        Some((point.x, point.y))
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn cursor_position() -> Option<(i32, i32)> {
    None
}

/// Whether the left mouse button is currently held down.
#[cfg(windows)]
pub fn left_button_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};

    (unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } as u16 & 0x8000) != 0
}

#[cfg(not(windows))]
pub fn left_button_down() -> bool {
    false
}

#[cfg(windows)]
static MOUSE_TRACKER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static MOUSE_TRACKER_THREAD: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);
#[cfg(windows)]
static MOUSE_TRACKER_STOP: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Install the global low-level mouse hook used for hover detection. Calling it
/// while the hook is already running is a no-op.
#[cfg(windows)]
pub fn spawn_mouse_tracker(app: &tauri::AppHandle) {
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::OnceLock;

    static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
    static LAST_TICK_MS: AtomicU64 = AtomicU64::new(0);
    static LAST_X: AtomicU32 = AtomicU32::new(u32::MAX);
    static LAST_Y: AtomicU32 = AtomicU32::new(u32::MAX);
    static LEFT_DOWN: AtomicBool = AtomicBool::new(false);

    let _ = APP.set(app.clone());
    if MOUSE_TRACKER.swap(true, Ordering::SeqCst) {
        return;
    }
    MOUSE_TRACKER_STOP.store(false, Ordering::SeqCst);

    let spawned = std::thread::Builder::new()
        .name("screen-assist-hover".to_string())
        .spawn(|| {
            use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
            use windows::Win32::System::Threading::GetCurrentThreadId;
            use windows::Win32::UI::WindowsAndMessaging::{
                CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
                UnhookWindowsHookEx, MSLLHOOKSTRUCT, MSG, WH_MOUSE_LL, WM_LBUTTONDOWN,
                WM_LBUTTONUP, WM_MOUSEMOVE,
            };

            fn report(x: i32, y: i32, left_down: bool) {
                if let Some(app) = APP.get() {
                    crate::hover::handle_cursor(app, x, y, left_down);
                }
            }

            unsafe extern "system" fn hook_proc(
                code: i32,
                wparam: WPARAM,
                lparam: LPARAM,
            ) -> LRESULT {
                if code >= 0 {
                    let message = wparam.0 as u32;
                    let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                    let x = info.pt.x;
                    let y = info.pt.y;
                    match message {
                        WM_LBUTTONDOWN => {
                            LEFT_DOWN.store(true, Ordering::Relaxed);
                            report(x, y, true);
                        }
                        WM_LBUTTONUP => {
                            LEFT_DOWN.store(false, Ordering::Relaxed);
                            report(x, y, false);
                        }
                        WM_MOUSEMOVE => {
                            let now_ms = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|duration| duration.as_millis() as u64)
                                .unwrap_or(0);
                            let last_ms = LAST_TICK_MS.load(Ordering::Relaxed);
                            // Throttle to roughly 30 updates per second.
                            if now_ms.saturating_sub(last_ms) >= 33 {
                                LAST_TICK_MS.store(now_ms, Ordering::Relaxed);
                                let previous_x = LAST_X.swap(x as u32, Ordering::Relaxed);
                                let previous_y = LAST_Y.swap(y as u32, Ordering::Relaxed);
                                if previous_x != x as u32 || previous_y != y as u32 {
                                    report(x, y, LEFT_DOWN.load(Ordering::Relaxed));
                                }
                            }
                        }
                        _ => {}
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
                    tracing::warn!("Could not install the Screen Assist hover hook: {err}");
                    MOUSE_TRACKER.store(false, Ordering::SeqCst);
                    return;
                }
            };

            MOUSE_TRACKER_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);

            if MOUSE_TRACKER_STOP.load(Ordering::SeqCst) {
                // stop_mouse_tracker ran before the hook thread was ready.
                let _ = unsafe { UnhookWindowsHookEx(hook) };
                MOUSE_TRACKER_THREAD.store(0, Ordering::SeqCst);
                MOUSE_TRACKER.store(false, Ordering::SeqCst);
                return;
            }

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
            MOUSE_TRACKER_THREAD.store(0, Ordering::SeqCst);
            MOUSE_TRACKER.store(false, Ordering::SeqCst);
        });

    if spawned.is_err() {
        MOUSE_TRACKER.store(false, Ordering::SeqCst);
    }
}

#[cfg(not(windows))]
pub fn spawn_mouse_tracker(_app: &tauri::AppHandle) {}

/// Ask the mouse hook thread to exit its message loop and unhook, then wait
/// briefly for it to finish so a quick re-entry can install a fresh hook.
#[cfg(windows)]
pub fn stop_mouse_tracker() {
    use std::sync::atomic::Ordering;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};

    if !MOUSE_TRACKER.load(Ordering::SeqCst) {
        return;
    }
    MOUSE_TRACKER_STOP.store(true, Ordering::SeqCst);
    let thread_id = MOUSE_TRACKER_THREAD.load(Ordering::SeqCst);
    if thread_id != 0 {
        let _ = unsafe { PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
    for _ in 0..100 {
        if !MOUSE_TRACKER.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[cfg(not(windows))]
pub fn stop_mouse_tracker() {}
