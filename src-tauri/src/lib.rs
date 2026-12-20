mod audio;
mod capture;
mod commands;
mod config;
mod error;
mod events;
mod hotkey;
mod hover;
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

/// Headless Screen Assist check used by CI and `--selftest --screen` (plus
/// `--multi` for the multi-page path): capture the primary display once per
/// Page, encode each as the JPEG sent to the vision model, build the small
/// header thumbnail, compute dhash, and print dimensions and page count.
pub fn run_screen_selftest(multi: bool) -> i32 {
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
    let pages = if multi { 2usize } else { 1usize };
    let outcome = runtime.block_on(async {
        let started = std::time::Instant::now();
        let mut width = 0u32;
        let mut height = 0u32;
        let mut jpeg_bytes = 0usize;
        let mut hash = 0u64;
        let mut captured: Vec<Vec<u8>> = Vec::with_capacity(pages);
        for _ in 0..pages {
            let frame = capture::capture_primary().map_err(|err| err.to_string())?;
            width = frame.width;
            height = frame.height;
            let jpeg = frame
                .vision_jpeg(capture::VISION_MAX_EDGE, capture::DEFAULT_JPEG_QUALITY)
                .map_err(|err| err.to_string())?;
            jpeg_bytes = jpeg.len();
            let _thumb = frame
                .thumbnail_png_data_url(32)
                .map_err(|err| err.to_string())?;
            let _data_url = capture::jpeg_data_url(&jpeg);
            hash = capture::dhash(&frame);
            captured.push(jpeg);
        }
        let request = vision::VisionRequest::new(captured);
        let body = vision::build_request_body(&vision::VisionConfig::default(), &request);
        let blocks = body["messages"][1]["content"]
            .as_array()
            .map(|content| content.len())
            .unwrap_or(0);
        if blocks != pages + 1 {
            return Err(format!(
                "Vision request had {blocks} content blocks for {pages} pages"
            ));
        }
        Ok::<_, String>((width, height, jpeg_bytes, started.elapsed().as_millis() as u64, hash, pages))
    });
    match outcome {
        Ok((width, height, jpeg_bytes, ms, hash, pages)) => {
            println!(
                "SELFTEST_SCREEN_OK width={width} height={height} jpeg_bytes={jpeg_bytes} ms={ms} hash={hash} pages={pages}"
            );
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
            commands::add_page,
            commands::solve_pages,
            commands::reset_pages,
            commands::remove_page,
            commands::start_screen_loop,
            commands::stop_screen_loop,
            commands::toggle_screen_loop,
            commands::set_overlay_mode,
            commands::get_overlay_mode,
            commands::enter_screen_assist,
            commands::exit_screen_assist,
            commands::exit_screen_mode,
            commands::set_screen_overlay_bounds,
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

            if let Some(overlay) = app.get_webview_window("overlay") {
                if let Err(err) =
                    win32::apply_capture_protection(&overlay, cfg.capture_protection)
                {
                    tracing::warn!("{err}");
                }
                if let Err(err) = win32::set_noactivate(&overlay) {
                    tracing::warn!("{err}");
                }
                let _ = overlay.set_ignore_cursor_events(!state.is_interactive());
                let _ = overlay.set_always_on_top(true);
                let _ = overlay.hide();
            }

            if let Some(screen) = app.get_webview_window("screen-overlay") {
                if let Err(err) = win32::apply_capture_protection(&screen, true) {
                    tracing::warn!("{err}");
                }
                if let Err(err) = win32::set_noactivate(&screen) {
                    tracing::warn!("{err}");
                }
                // The compact card starts click-through; the hover hook makes it
                // interactive only while the cursor is over it.
                let _ = screen.set_ignore_cursor_events(true);
                let _ = screen.set_always_on_top(true);
                let _ = screen.hide();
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
            match event {
                // Closing either window only hides it; recording keeps running in the tray.
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    let app = window.app_handle();
                    let state = app.state::<AppState>();
                    if !state.quitting.load(Ordering::SeqCst) {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
                // Keep the hover rectangle and saved bounds in sync while the
                // Screen Assist card is dragged or resized.
                tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) => {
                    if window.label() == "screen-overlay" {
                        let app = window.app_handle();
                        hover::sync_rect_from_window(app);
                        if let Some(screen) = app.get_webview_window("screen-overlay") {
                            if let (Ok(position), Ok(size)) =
                                (screen.outer_position(), screen.outer_size())
                            {
                                app.state::<AppState>().set_screen_bounds(Some(
                                    state::ScreenBounds {
                                        x: position.x,
                                        y: position.y,
                                        width: size.width,
                                        height: size.height,
                                    },
                                ));
                            }
                        }
                        hover::refresh(app);
                    }
                }
                _ => {}
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Echo Notes");
}
