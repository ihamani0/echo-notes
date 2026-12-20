// Typed wrappers around the Tauri commands exposed by `src-tauri/src/commands.rs`.
import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  AppInfo,
  AudioDeviceInfo,
  CaptureDto,
  OverlayMode,
  ScreenSnapshot,
  SessionSnapshot,
  SessionStatus,
} from "./types";

export function getConfig(): Promise<AppConfig> {
  return invoke<AppConfig>("get_config");
}

export function saveConfig(config: AppConfig): Promise<AppConfig> {
  return invoke<AppConfig>("save_config", { config });
}

export function listAudioDevices(): Promise<AudioDeviceInfo[]> {
  return invoke<AudioDeviceInfo[]>("list_audio_devices");
}

export function startRecording(): Promise<void> {
  return invoke<void>("start_recording");
}

export function stopRecording(): Promise<void> {
  return invoke<void>("stop_recording");
}

export function getStatus(): Promise<SessionStatus> {
  return invoke<SessionStatus>("get_status");
}

export function getCurrentSession(): Promise<SessionSnapshot | null> {
  return invoke<SessionSnapshot | null>("get_current_session");
}

export function generateNotes(): Promise<void> {
  return invoke<void>("generate_notes");
}

export function getOverlayInteractive(): Promise<boolean> {
  return invoke<boolean>("get_overlay_interactive");
}

export function setOverlayInteractive(interactive: boolean): Promise<void> {
  return invoke<void>("set_overlay_interactive", { interactive });
}

export function showOverlay(): Promise<void> {
  return invoke<void>("show_overlay");
}

export function hideOverlay(): Promise<void> {
  return invoke<void>("hide_overlay");
}

export function openExportsFolder(): Promise<void> {
  return invoke<void>("open_exports_folder");
}

export function openSessionsFolder(): Promise<void> {
  return invoke<void>("open_sessions_folder");
}

export function exportCurrentSession(): Promise<string> {
  return invoke<string>("export_current_session");
}

export function getAppInfo(): Promise<AppInfo> {
  return invoke<AppInfo>("get_app_info");
}

export function takeStartupWarning(): Promise<string | null> {
  return invoke<string | null>("take_startup_warning");
}

export function captureScreen(): Promise<CaptureDto> {
  return invoke<CaptureDto>("capture_screen");
}

export function captureAndSolve(): Promise<void> {
  return invoke<void>("capture_and_solve");
}

export function captureFrameOnly(): Promise<CaptureDto> {
  return invoke<CaptureDto>("capture_frame_only");
}

export function addPage(): Promise<void> {
  return invoke<void>("add_page");
}

export function solvePages(): Promise<void> {
  return invoke<void>("solve_pages");
}

export function resetPages(): Promise<void> {
  return invoke<void>("reset_pages");
}

export function removePage(index: number): Promise<void> {
  return invoke<void>("remove_page", { index });
}

export function startScreenLoop(fps?: number, autoSolve?: boolean): Promise<void> {
  return invoke<void>("start_screen_loop", {
    fps: fps ?? null,
    autoSolve: autoSolve ?? null,
  });
}

export function stopScreenLoop(): Promise<void> {
  return invoke<void>("stop_screen_loop");
}

export function toggleScreenLoop(): Promise<boolean> {
  return invoke<boolean>("toggle_screen_loop");
}

export function setOverlayMode(mode: OverlayMode): Promise<void> {
  return invoke<void>("set_overlay_mode", { mode });
}

export function getOverlayMode(): Promise<OverlayMode> {
  return invoke<OverlayMode>("get_overlay_mode");
}

export function enterScreenAssist(): Promise<void> {
  return invoke<void>("enter_screen_assist");
}

export function exitScreenAssist(): Promise<void> {
  return invoke<void>("exit_screen_assist");
}

export function exitScreenMode(): Promise<void> {
  return invoke<void>("exit_screen_mode");
}

export function setScreenOverlayBounds(
  x: number,
  y: number,
  width: number,
  height: number,
): Promise<void> {
  return invoke<void>("set_screen_overlay_bounds", { x, y, width, height });
}

export function screenReset(): Promise<void> {
  return invoke<void>("screen_reset");
}

export function getScreenState(): Promise<ScreenSnapshot> {
  return invoke<ScreenSnapshot>("get_screen_state");
}

export function quitApp(): Promise<void> {
  return invoke<void>("quit_app");
}
