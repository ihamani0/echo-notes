// Shared data shapes. These mirror the serde structs in `src-tauri/src`.

export interface AppConfig {
  deepgramApiKey: string;
  openaiApiKey: string;
  openaiModel: string;
  globalShortcut: string;
  audioDeviceId: string | null;
  overlayOpacity: number;
  overlayClickThrough: boolean;
  captureProtection: boolean;
  autoExport: boolean;
  notesPrompt: string;
}

export type SessionPhase = "idle" | "starting" | "recording" | "stopping" | "error";

export interface SessionStatus {
  state: SessionPhase;
  sessionId: string | null;
  startedAt: string | null;
  message: string | null;
}

export interface TranscriptLine {
  text: string;
  timestamp: string;
}

export interface SessionSnapshot {
  id: string;
  startedAt: string;
  transcript: TranscriptLine[];
  notes: string;
}

export interface SessionStartedPayload {
  id: string;
  startedAt: string;
}

export interface SessionStoppedPayload {
  id: string;
  path: string;
  exportedPath: string | null;
}

export interface TextPayload {
  text: string;
}

export interface FinalTranscriptPayload {
  text: string;
  timestamp: string;
}

export interface NotesCompletePayload {
  notes: string;
  error: string | null;
}

export interface LevelPayload {
  level: number;
}

export interface InteractivePayload {
  interactive: boolean;
}

export interface ErrorPayload {
  message: string;
}

export interface AudioDeviceInfo {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface AppInfo {
  version: string;
  configPath: string;
  sessionsDir: string;
  exportsDir: string;
}

export const DEFAULT_MODEL = "gpt-4o-mini";
export const DEFAULT_SHORTCUT = "CommandOrControl+Shift+E";
export const DEFAULT_NOTES_PROMPT =
  'You are an expert meeting note-taker. Turn the transcript into concise, well-structured Markdown notes. Start with a one-paragraph summary, then list the key points and decisions, then list action items with owners when they are mentioned. Only use facts present in the transcript; if something is unclear, say so. If there are no action items, write "None".';
