// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let selftest = args.iter().any(|arg| arg == "--selftest");
    let screen = args.iter().any(|arg| arg == "--screen");
    if selftest && screen {
        let multi = args.iter().any(|arg| arg == "--multi");
        std::process::exit(echonotes_lib::run_screen_selftest(multi));
    }
    echonotes_lib::run()
}
