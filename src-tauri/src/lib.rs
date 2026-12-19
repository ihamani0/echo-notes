mod audio;
mod capture;
mod commands;
mod config;
mod error;
mod events;
mod hotkey;
mod llm;
mod pipeline;
mod session;
mod state;
mod stt;
mod tray;
mod vad;
mod vision;
mod win32;

use state::AppState;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::Manager;

/// Headless Screen Assist check used by CI and `--selftest --screen`:
/// capture the primary display, encode as JPEG, compute dhash, and print dimensions.
pub fn run_screen_selftest() -> i32 {
    capture::init_dpi_awareness();
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            eprintln!("SELFTEST_SCREEN_FAIL could not start the screen check runtime: {err}");
            return 1;
        }
    };
    let outcome = runtime.block_on(async {
        let frame = capture::capture_primary().map_err(|err| err.to_string())?;
        let width = frame.width;
        let height = frame.height;
        let jpeg = frame.jpeg(crate::capture::DEFAULT_JPEG_QUALITY)
            .map_err(|err| err.to_string())?;
        let jpeg_bytes = jpeg.len();
        let _data_url = capture::encode_jpeg_data_url(&frame, crate::capture::DEFAULT_JPEG_QUALITY)
            .map_err(|err| err.to_string())?;
        let hash = capture::dhash(&frame);
        Ok::<_, String>((width, height, jpeg_bytes, hash))
    });
    match outcome {
        Ok((width, height, jpeg_bytes, hash)) => {
            println!("SELFTEST_SCREEN_OK width={width} height={height} jpeg_bytes={jpeg_bytes} hash={hash}");
            0
        }
        Err(err) => {
            eprintln!("SELFTEST_SCREEN_FAIL {err}");
            1
        }
    }
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("echonotes_lib=info")),
        )
        .with_target(false)
        .compact()
        .init();

    capture::init_dpi_awareness();

    tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::list_audio_devices,
            commands::start_recording,
            commands::stop_recording,
            commands::get_status,
            commands::get_current_session,
            commands::generate_notes,
            commands::get_overlay_interactive,
            commands::set_overlay_interactive,
            commands::show_overlay,
            commands::hide_overlay,
            commands::open_exports_folder,
            commands::open_sessions_folder,
            commands::export_current_session,
            commands::get_app_info,
            commands::take_startup_warning,
            commands::quit_app,
            commands::capture_screen,
            commands::capture_and_solve,
            commands::capture_frame_only,
            commands::start_screen_loop,
            commands::stop_screen_loop,
            commands::toggle_screen_loop,
            commands::set_click_through,
            commands::enable_drag_handle,
            commands::disable_drag_handle,
            commands::set_overlay_mode,
            commands::get_overlay_mode,
            commands::enter_screen_assist,
            commands::exit_screen_assist,
            commands::screen_reset,
            commands::get_screen_state,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            if let Err(err) = config::ensure_app_dirs() {
                tracing::warn!("{err}");
            }

            let cfg = config::load(&handle);
            let http = reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new());
            app.manage(AppState::new(cfg.clone(), http));

            let state = app.state::<AppState>();
            let tx = pipeline::spawn(handle.clone());
            if let Ok(mut guard) = state.pipeline_tx.lock() {
                *guard = Some(tx);
            }

            // The low-level cursor hook keeps the answer card following the
            // cursor even while the overlay window is click-through.
            win32::start_cursor_tracker(&handle);

            if let Some(overlay) = app.get_webview_window("overlay") {
                if let Err(err) =
                    win32::apply_capture_protection(&overlay, cfg.capture_protection)
                {
                    tracing::warn!("{err}");
                }
                let _ = overlay.set_ignore_cursor_events(!state.is_interactive());
                let _ = overlay.set_always_on_top(true);
                let _ = overlay.hide();
            }

            if let Err(err) = hotkey::register_all(&handle, &cfg, None) {
                tracing::warn!("{err}");
                if let Ok(mut warning) = state.startup_warning.lock() {
                    *warning = Some(err);
                }
            }

            tray::create(&handle)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing either window only hides it; recording keeps running in the tray.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let state = app.state::<AppState>();
                if !state.quitting.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Echo Notes");
}
