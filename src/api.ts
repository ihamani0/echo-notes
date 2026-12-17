// Typed wrappers around the Tauri commands exposed by `src-tauri/src/commands.rs`.
import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  AppInfo,
  AudioDeviceInfo,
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

export function quitApp(): Promise<void> {
  return invoke<void>("quit_app");
}
