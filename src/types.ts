// Shared data shapes. These mirror the serde structs in `src-tauri/src`.

export interface ScreenConfig {
  captureHotkey: string;
  appendHotkey: string;
  modeHotkey: string;
  autoRefreshFps: number;
  ocrLanguage: string;
  autoSolve: boolean;
  showWordHighlights: boolean;
  ocrBufferMaxChars: number;
  qaPrompt: string;
}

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
  screen: ScreenConfig;
}

export type OverlayMode = "notes" | "screen";

export interface OcrWord {
  text: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface ScreenCapture {
  /** `data:image/png;base64,...` full-resolution frame for the overlay. */
  image: string;
  width: number;
  height: number;
  text: string;
  lines: string[];
  words: OcrWord[];
  capturedAt: string;
}

export interface CaptureDto {
  pngBase64: string;
  width: number;
  height: number;
  ts: string;
}

export interface OcrResultPayload {
  capture: ScreenCapture | null;
  pageCount: number;
  text: string;
  words: OcrWord[];
}

export interface QaStartedPayload {
  pageCount: number;
  coding: boolean;
}

export interface QaCompletePayload {
  headline: string;
  detail: string;
  error: string | null;
}

export interface OverlayModePayload {
  mode: OverlayMode;
}

export interface ScreenSnapshot {
  mode: OverlayMode;
  coding: boolean;
  capture: ScreenCapture | null;
  pageCount: number;
  qaStreaming: boolean;
  qaText: string;
  qaHeadline: string;
  qaDetail: string;
  qaError: string | null;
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
export const DEFAULT_SCREEN_CAPTURE_HOTKEY = "CommandOrControl+Shift+Q";
export const DEFAULT_SCREEN_APPEND_HOTKEY = "CommandOrControl+Shift+W";
export const DEFAULT_SCREEN_MODE_HOTKEY = "CommandOrControl+Shift+1";
export const DEFAULT_SCREEN_LANGUAGE = "en-US";
export const DEFAULT_SCREEN_FPS = 1.0;
export const DEFAULT_SCREEN_MAX_CHARS = 2000;
export const DEFAULT_QA_PROMPT =
  "You are the visual Q&A assistant in Screen Assist. Read the captured screen image and its OCR text carefully, then answer what the screen is asking or showing. Reply in plain text with no Markdown headings or code fences unless writing code. First line: a short, direct answer headline of at most 14 words. Then a blank line, then a clear explanation with steps or details grounded in the screen. If the screen is missing information, say what is missing instead of guessing.\n\nScreen text:\n{{text}}";
export const DEFAULT_NOTES_PROMPT =
  'You are an expert meeting note-taker. Turn the transcript into concise, well-structured Markdown notes. Start with a one-paragraph summary, then list the key points and decisions, then list action items with owners when they are mentioned. Only use facts present in the transcript; if something is unclear, say so. If there are no action items, write "None".';
