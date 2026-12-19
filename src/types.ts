// Shared data shapes. These mirror the serde structs in `src-tauri/src`.

export interface ScreenConfig {
  captureHotkey: string;
  frameHotkey: string;
  modeHotkey: string;
  loopHotkey: string;
  captureFps: number;
  visionModel: string;
  visionDetail: string;
  jpegQuality: number;
  dedupeThreshold: number;
  maxTokens: number;
  visionPrompt: string;
  showDragHandle: boolean;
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

export interface ScreenCapture {
  /** `data:image/jpeg;base64,...` frame behind the answer card. */
  image: string;
  width: number;
  height: number;
  capturedAt: string;
}

export interface CaptureDto {
  pngBase64: string;
  width: number;
  height: number;
  ts: string;
}

export interface CaptureFramePayload {
  image: string;
  width: number;
  height: number;
  ts: string;
  ms: number;
}

export interface VisionCompletePayload {
  headline: string;
  detail: string;
  error: string | null;
}

export interface CursorPosPayload {
  x: number;
  y: number;
}

export interface ScreenLoopPayload {
  active: boolean;
}

export interface ScreenSnapshot {
  mode: OverlayMode;
  capture: ScreenCapture | null;
  visionStreaming: boolean;
  visionChunk: string;
  visionHeadline: string;
  visionDetail: string;
  visionError: string | null;
  loopActive: boolean;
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

export interface OverlayModePayload {
  mode: OverlayMode;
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
export const DEFAULT_SCREEN_FRAME_HOTKEY = "CommandOrControl+Shift+W";
export const DEFAULT_SCREEN_MODE_HOTKEY = "CommandOrControl+Shift+1";
export const DEFAULT_SCREEN_LOOP_HOTKEY = "CommandOrControl+Shift+L";
export const DEFAULT_CAPTURE_FPS = 1.0;
export const DEFAULT_VISION_MODEL = "gpt-4o-mini";
export const DEFAULT_VISION_DETAIL = "low";
export const DEFAULT_JPEG_QUALITY = 70;
export const DEFAULT_DEDUPE_THRESHOLD = 6;
export const DEFAULT_VISION_MAX_TOKENS = 300;
export const DEFAULT_VISION_PROMPT =
  'You are the Screen Assist vision assistant. Read the captured screen image and answer what the screen is asking or showing. Reply in exactly two lines:\nLine 1: the direct answer only — a letter, number, short word, or code identifier. No prefix and no punctuation.\nLine 2: one short sentence of reasoning (maximum 25 words).\nIf the screen contains no question, reply "N/A" on line 1 and a one-sentence description on line 2.';
export const DEFAULT_NOTES_PROMPT =
  'You are an expert meeting note-taker. Turn the transcript into concise, well-structured Markdown notes. Start with a one-paragraph summary, then list the key points and decisions, then list action items with owners when they are mentioned. Only use facts present in the transcript; if something is unclear, say so. If there are no action items, write "None".';
