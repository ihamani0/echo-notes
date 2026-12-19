import { create } from "zustand";
import type {
  AppConfig,
  CaptureFramePayload,
  OverlayMode,
  ScreenSnapshot,
  SessionSnapshot,
  SessionStatus,
  SessionStoppedPayload,
  TranscriptLine,
  VisionCompletePayload,
} from "./types";

export type ToastKind = "error" | "success" | "info";

export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
}

export type ControlTab = "session" | "general" | "audio" | "screen" | "overlay" | "advanced";

export interface CursorPosition {
  x: number;
  y: number;
}

interface HydratePayload {
  config: AppConfig;
  status: SessionStatus;
  snapshot: SessionSnapshot | null;
  interactive: boolean;
  overlayMode: OverlayMode;
  screen: ScreenSnapshot;
}

type SessionEvent =
  | { type: "started"; id: string; startedAt: string }
  | { type: "stopped"; payload: SessionStoppedPayload }
  | { type: "partial"; text: string }
  | { type: "final"; line: TranscriptLine }
  | { type: "notesStarted" }
  | { type: "notesChunk"; text: string }
  | { type: "notesComplete"; notes: string; error: string | null }
  | { type: "exported"; path: string };

type ScreenEvent =
  | { type: "mode"; mode: OverlayMode }
  | { type: "capture"; payload: CaptureFramePayload }
  | { type: "visionStarted" }
  | { type: "visionChunk"; text: string }
  | { type: "visionComplete"; payload: VisionCompletePayload }
  | { type: "loop"; active: boolean }
  | { type: "reset" };

export interface AppScreenState {
  overlayMode: OverlayMode;
  /** `data:image/jpeg;base64,...` for the most recent capture preview. */
  lastCapture: string | null;
  captureWidth: number;
  captureHeight: number;
  cursor: CursorPosition;
  visionText: string;
  visionHeadline: string;
  visionDetail: string;
  visionStreaming: boolean;
  visionError: string | null;
  visionStartedAtMs: number | null;
  visionLastMs: number | null;
  captureLastMs: number | null;
  loopActive: boolean;
}

export interface AppStore extends AppScreenState {
  hydrated: boolean;
  hydrationError: string | null;
  config: AppConfig | null;
  status: SessionStatus;
  session: SessionSnapshot | null;
  partial: string;
  notesStreaming: boolean;
  notesError: string | null;
  exportedPath: string | null;
  lastStopped: SessionStoppedPayload | null;
  level: number;
  interactive: boolean;
  toasts: Toast[];

  hydrate: (payload: HydratePayload) => void;
  finishHydration: (error?: string | null) => void;
  applyConfig: (config: AppConfig) => void;
  applyStatus: (status: SessionStatus) => void;
  applySessionStarted: (id: string, startedAt: string) => void;
  applySessionStopped: (payload: SessionStoppedPayload) => void;
  applyPartial: (text: string) => void;
  applyFinal: (line: TranscriptLine) => void;
  applyNotesStarted: () => void;
  applyNotesChunk: (text: string) => void;
  applyNotesComplete: (notes: string, error: string | null) => void;
  applyLevel: (level: number) => void;
  applyInteractive: (interactive: boolean) => void;
  applyExported: (path: string) => void;
  clearNotesError: () => void;
  applyOverlayMode: (mode: OverlayMode) => void;
  applyCaptureFrame: (payload: CaptureFramePayload) => void;
  applyVisionStarted: () => void;
  applyVisionChunk: (text: string) => void;
  applyVisionComplete: (payload: VisionCompletePayload) => void;
  applyScreenLoop: (active: boolean) => void;
  resetScreenSession: () => void;
  setCursor: (cursor: CursorPosition) => void;
  pushToast: (kind: ToastKind, message: string) => void;
  dismissToast: (id: number) => void;
}

interface SessionState {
  session: SessionSnapshot | null;
  partial: string;
  notesStreaming: boolean;
  notesError: string | null;
  exportedPath: string | null;
  lastStopped: SessionStoppedPayload | null;
}

// Live values that arrived while the initial commands were in flight. They are
// newer than the fetched snapshots, so hydration must not overwrite them.
let liveStatus = false;
let liveConfig = false;
let liveInteractive = false;
// Session-scoped events that arrive before hydration finishes, replayed onto
// the fetched snapshot once it resolves.
let pendingEvents: SessionEvent[] = [];
// Screen Assist events arriving before hydration are replayed on top of the
// fetched screen snapshot in the same order.
let pendingScreenEvents: ScreenEvent[] = [];

function cloneSnapshot(snapshot: SessionSnapshot | null): SessionSnapshot | null {
  if (!snapshot) return null;
  return {
    id: snapshot.id,
    startedAt: snapshot.startedAt,
    transcript: snapshot.transcript.map((line) => ({ ...line })),
    notes: snapshot.notes,
  };
}

function hasLine(lines: TranscriptLine[], line: TranscriptLine): boolean {
  return lines.some((existing) => existing.timestamp === line.timestamp && existing.text === line.text);
}

function reduceEvent(state: SessionState, event: SessionEvent): SessionState {
  switch (event.type) {
    case "started":
      return {
        session: { id: event.id, startedAt: event.startedAt, transcript: [], notes: "" },
        partial: "",
        notesStreaming: false,
        notesError: null,
        exportedPath: null,
        lastStopped: null,
      };
    case "stopped":
      return {
        ...state,
        partial: "",
        lastStopped: event.payload,
        exportedPath: event.payload.exportedPath,
      };
    case "partial":
      return { ...state, partial: event.text };
    case "final":
      if (!state.session) return { ...state, partial: "" };
      if (hasLine(state.session.transcript, event.line)) return { ...state, partial: "" };
      return {
        ...state,
        partial: "",
        session: {
          ...state.session,
          transcript: [...state.session.transcript, event.line],
        },
      };
    case "notesStarted":
      return {
        ...state,
        notesStreaming: true,
        notesError: null,
        session: state.session ? { ...state.session, notes: "" } : state.session,
      };
    case "notesChunk":
      return {
        ...state,
        notesStreaming: true,
        notesError: null,
        session: state.session
          ? { ...state.session, notes: state.session.notes + event.text }
          : state.session,
      };
    case "notesComplete":
      return {
        ...state,
        notesStreaming: false,
        notesError: event.error,
        session: state.session ? { ...state.session, notes: event.notes } : state.session,
      };
    case "exported":
      return { ...state, exportedPath: event.path };
  }
}

/**
 * Combine a fetched session snapshot with events that arrived during hydration.
 * Transcript lines are de-duplicated by timestamp + text, and notes chunks that
 * the snapshot already contains are not appended a second time.
 */
function mergePendingEvents(snapshot: SessionSnapshot | null): SessionState {
  let state: SessionState = {
    session: cloneSnapshot(snapshot),
    partial: "",
    notesStreaming: false,
    notesError: null,
    exportedPath: null,
    lastStopped: null,
  };
  let chunks: string[] = [];

  const flushChunks = () => {
    if (chunks.length === 0) return;
    if (state.session) {
      let included = 0;
      for (let count = chunks.length; count >= 1; count--) {
        const candidate = chunks.slice(0, count).join("");
        if (candidate.length > 0 && state.session.notes.endsWith(candidate)) {
          included = count;
          break;
        }
      }
      const rest = chunks.slice(included).join("");
      if (rest) {
        state = { ...state, session: { ...state.session, notes: state.session.notes + rest } };
      }
    }
    chunks = [];
  };

  for (const event of pendingEvents) {
    if (event.type === "notesChunk") {
      chunks.push(event.text);
      state = { ...state, notesStreaming: true, notesError: null };
      continue;
    }
    flushChunks();
    state = reduceEvent(state, event);
  }
  flushChunks();
  pendingEvents = [];
  return state;
}

function defaultCursor(): CursorPosition {
  if (typeof window === "undefined") return { x: 720, y: 360 };
  const width = window.innerWidth || 1280;
  const height = window.innerHeight || 720;
  return { x: Math.round(width * 0.62), y: Math.round(height * 0.3) };
}

function hiddenScreenState(overlayMode: OverlayMode, cursor: CursorPosition): AppScreenState {
  return {
    overlayMode,
    lastCapture: null,
    captureWidth: 0,
    captureHeight: 0,
    cursor,
    visionText: "",
    visionHeadline: "",
    visionDetail: "",
    visionStreaming: false,
    visionError: null,
    visionStartedAtMs: null,
    visionLastMs: null,
    captureLastMs: null,
    loopActive: false,
  };
}

function initialScreenState(): AppScreenState {
  return hiddenScreenState("notes", defaultCursor());
}

function screenStateFromSnapshot(
  snapshot: ScreenSnapshot,
  overlayMode: OverlayMode,
): AppScreenState {
  const capture = snapshot.capture;
  return {
    overlayMode,
    lastCapture: capture?.image ?? null,
    captureWidth: capture?.width ?? 0,
    captureHeight: capture?.height ?? 0,
    cursor: defaultCursor(),
    visionText: snapshot.visionChunk,
    visionHeadline: snapshot.visionHeadline,
    visionDetail: snapshot.visionDetail,
    visionStreaming: snapshot.visionStreaming,
    visionError: snapshot.visionError,
    visionStartedAtMs: snapshot.visionStreaming ? Date.now() : null,
    visionLastMs: null,
    captureLastMs: null,
    loopActive: snapshot.loopActive,
  };
}

function reduceScreenEvent(state: AppScreenState, event: ScreenEvent): AppScreenState {
  switch (event.type) {
    case "mode": {
      if (event.mode === state.overlayMode) return state;
      // Both entering and leaving Screen Assist reset its capture, answer, and
      // screen loop on the backend; mirror that immediately.
      return hiddenScreenState(event.mode, state.cursor);
    }
    case "capture": {
      const { image, width, height, ms } = event.payload;
      return {
        ...state,
        lastCapture: image,
        captureWidth: width,
        captureHeight: height,
        captureLastMs: Math.max(0, ms),
      };
    }
    case "visionStarted": {
      return {
        ...state,
        visionStreaming: true,
        visionText: "",
        visionHeadline: "",
        visionDetail: "",
        visionError: null,
        visionStartedAtMs: Date.now(),
        visionLastMs: null,
      };
    }
    case "visionChunk": {
      if (!event.text) return state;
      return { ...state, visionStreaming: true, visionText: state.visionText + event.text };
    }
    case "visionComplete": {
      const { headline, detail, error } = event.payload;
      const isClear = !headline && !detail && !error;
      if (isClear) {
        return {
          ...state,
          visionStreaming: false,
          visionText: "",
          visionHeadline: "",
          visionDetail: "",
          visionError: null,
          visionStartedAtMs: null,
          visionLastMs: null,
        };
      }
      const elapsed = error
        ? null
        : state.visionStartedAtMs != null
          ? Math.max(0, Date.now() - state.visionStartedAtMs)
          : state.visionLastMs;
      return {
        ...state,
        visionStreaming: false,
        visionText: error ? "" : state.visionText,
        visionHeadline: headline,
        visionDetail: detail,
        visionError: error,
        visionStartedAtMs: null,
        visionLastMs: elapsed,
      };
    }
    case "loop":
      return { ...state, loopActive: event.active };
    case "reset":
      return hiddenScreenState(state.overlayMode, state.cursor);
  }
}

function mergePendingScreenEvents(base: AppScreenState): AppScreenState {
  let state = base;
  const queued = pendingScreenEvents;
  pendingScreenEvents = [];
  for (const event of queued) {
    state = reduceScreenEvent(state, event);
  }
  return state;
}

const initialState = {
  hydrated: false,
  hydrationError: null as string | null,
  config: null as AppConfig | null,
  status: { state: "idle", sessionId: null, startedAt: null, message: null } as SessionStatus,
  session: null as SessionSnapshot | null,
  partial: "",
  notesStreaming: false,
  notesError: null as string | null,
  exportedPath: null as string | null,
  lastStopped: null as SessionStoppedPayload | null,
  level: 0,
  interactive: false,
  toasts: [] as Toast[],
  ...initialScreenState(),
};

let toastSequence = 0;

export const useAppStore = create<AppStore>((set, get) => {
  const dispatch = (event: SessionEvent) => {
    if (!get().hydrated) {
      pendingEvents.push(event);
      return;
    }
    set((state) => reduceEvent(state, event));
  };

  const dispatchScreen = (event: ScreenEvent) => {
    if (!get().hydrated) {
      pendingScreenEvents.push(event);
      return;
    }
    set((state) => reduceScreenEvent(state, event));
  };

  return {
    ...initialState,

    hydrate: ({ config, status, snapshot, interactive, overlayMode, screen }) => {
      const current = get();
      const merged = mergePendingEvents(snapshot);
      const mergedScreen = mergePendingScreenEvents(
        screenStateFromSnapshot(screen, overlayMode),
      );
      const keepStatus = liveStatus;
      const keepConfig = liveConfig;
      const keepInteractive = liveInteractive;
      liveStatus = false;
      liveConfig = false;
      liveInteractive = false;
      set({
        hydrated: true,
        hydrationError: null,
        config: keepConfig && current.config ? current.config : config,
        status: keepStatus ? current.status : status,
        interactive: keepInteractive ? current.interactive : interactive,
        ...merged,
        ...mergedScreen,
      });
    },

    finishHydration: (error) => {
      const merged = mergePendingEvents(null);
      const mergedScreen = mergePendingScreenEvents(initialScreenState());
      liveStatus = false;
      liveConfig = false;
      liveInteractive = false;
      set({
        hydrated: true,
        hydrationError: error ?? null,
        ...merged,
        ...mergedScreen,
      });
    },

    applyConfig: (config) => {
      liveConfig = true;
      set({ config });
    },

    applyStatus: (status) => {
      liveStatus = true;
      set({ status });
    },

    applySessionStarted: (id, startedAt) => dispatch({ type: "started", id, startedAt }),
    applySessionStopped: (payload) => dispatch({ type: "stopped", payload }),
    applyPartial: (text) => dispatch({ type: "partial", text }),
    applyFinal: (line) => dispatch({ type: "final", line }),
    applyNotesStarted: () => dispatch({ type: "notesStarted" }),
    applyNotesChunk: (text) => dispatch({ type: "notesChunk", text }),
    applyNotesComplete: (notes, error) => dispatch({ type: "notesComplete", notes, error }),
    applyExported: (path) => dispatch({ type: "exported", path }),

    applyLevel: (level) =>
      set({ level: Number.isFinite(level) ? Math.min(1, Math.max(0, level)) : 0 }),

    applyInteractive: (interactive) => {
      liveInteractive = true;
      set({ interactive });
    },

    clearNotesError: () => set({ notesError: null }),

    applyOverlayMode: (mode) => dispatchScreen({ type: "mode", mode }),
    applyCaptureFrame: (payload) => dispatchScreen({ type: "capture", payload }),
    applyVisionStarted: () => dispatchScreen({ type: "visionStarted" }),
    applyVisionChunk: (text) => dispatchScreen({ type: "visionChunk", text }),
    applyVisionComplete: (payload) => dispatchScreen({ type: "visionComplete", payload }),
    applyScreenLoop: (active) => dispatchScreen({ type: "loop", active }),
    resetScreenSession: () => dispatchScreen({ type: "reset" }),
    setCursor: (cursor) => set({ cursor }),

    pushToast: (kind, message) => {
      const text = message.trim();
      if (!text) return;
      const existing = get().toasts.find((toast) => toast.kind === kind && toast.message === text);
      if (existing) return;
      const id = ++toastSequence;
      const toast: Toast = { id, kind, message: text };
      set((state) => ({ toasts: [...state.toasts.slice(-3), toast] }));
      const lifetime = kind === "error" ? 7000 : 4000;
      window.setTimeout(() => get().dismissToast(id), lifetime);
    },

    dismissToast: (id) =>
      set((state) => ({ toasts: state.toasts.filter((toast) => toast.id !== id) })),
  };
});
