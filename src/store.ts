import { create } from "zustand";
import type {
  AppConfig,
  CaptureDto,
  OcrResultPayload,
  OcrWord,
  OverlayMode,
  QaCompletePayload,
  QaStartedPayload,
  ScreenSnapshot,
  SessionSnapshot,
  SessionStatus,
  SessionStoppedPayload,
  TranscriptLine,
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
  ocrText: string;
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
  | { type: "ocrResult"; payload: OcrResultPayload }
  | { type: "qaStarted"; payload: QaStartedPayload }
  | { type: "qaChunk"; text: string }
  | { type: "qaComplete"; payload: QaCompletePayload }
  | { type: "capture"; dto: CaptureDto; elapsedMs: number };

export interface AppScreenState {
  overlayMode: OverlayMode;
  coding: boolean;
  /** `data:image/png;base64,...` for the frame behind the overlay. */
  lastCapture: string | null;
  captureWidth: number;
  captureHeight: number;
  ocrText: string;
  ocrPages: number;
  ocrWords: OcrWord[];
  cursor: CursorPosition;
  qaText: string;
  qaHeadline: string;
  qaDetail: string;
  qaStreaming: boolean;
  qaError: string | null;
  qaStartedAtMs: number | null;
  qaLastMs: number | null;
  captureLastMs: number | null;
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
  applyOcrResult: (payload: OcrResultPayload) => void;
  applyQaStarted: (pageCount: number, coding: boolean) => void;
  applyQaChunk: (text: string) => void;
  applyQaComplete: (payload: QaCompletePayload) => void;
  applyCapture: (dto: CaptureDto, elapsedMs: number) => void;
  applyScreenCoding: (coding: boolean) => void;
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
    coding: false,
    lastCapture: null,
    captureWidth: 0,
    captureHeight: 0,
    ocrText: "",
    ocrPages: 0,
    ocrWords: [],
    cursor,
    qaText: "",
    qaHeadline: "",
    qaDetail: "",
    qaStreaming: false,
    qaError: null,
    qaStartedAtMs: null,
    qaLastMs: null,
    captureLastMs: null,
  };
}

function initialScreenState(): AppScreenState {
  return hiddenScreenState("notes", defaultCursor());
}

function cloneWords(words: OcrWord[] | null | undefined): OcrWord[] {
  return (words ?? []).map((word) => ({ ...word }));
}

function screenStateFromSnapshot(
  snapshot: ScreenSnapshot,
  overlayMode: OverlayMode,
  ocrText: string,
): AppScreenState {
  const capture = snapshot.capture;
  return {
    overlayMode,
    coding: snapshot.coding,
    lastCapture: capture?.image ?? null,
    captureWidth: capture?.width ?? 0,
    captureHeight: capture?.height ?? 0,
    ocrText: ocrText ?? capture?.text ?? "",
    ocrPages: snapshot.pageCount,
    ocrWords: cloneWords(capture?.words),
    cursor: defaultCursor(),
    qaText: snapshot.qaText,
    qaHeadline: snapshot.qaHeadline,
    qaDetail: snapshot.qaDetail,
    qaStreaming: snapshot.qaStreaming,
    qaError: snapshot.qaError,
    qaStartedAtMs: snapshot.qaStreaming ? Date.now() : null,
    qaLastMs: null,
    captureLastMs: null,
  };
}

function reduceScreenEvent(state: AppScreenState, event: ScreenEvent): AppScreenState {
  switch (event.type) {
    case "mode": {
      if (event.mode === state.overlayMode) return state;
      // Both entering and leaving Screen Assist reset its pages, answer, and
      // Coding state on the backend; mirror that immediately.
      return hiddenScreenState(event.mode, state.cursor);
    }
    case "ocrResult": {
      const { capture, pageCount, text, words } = event.payload;
      const latestWords = capture?.words?.length ? capture.words : words;
      return {
        ...state,
        lastCapture: capture?.image ?? null,
        captureWidth: capture?.width ?? 0,
        captureHeight: capture?.height ?? 0,
        ocrText: text ?? "",
        ocrPages: pageCount,
        ocrWords: capture ? cloneWords(latestWords) : [],
      };
    }
    case "qaStarted": {
      return {
        ...state,
        qaStreaming: true,
        qaText: "",
        qaHeadline: "",
        qaDetail: "",
        qaError: null,
        qaStartedAtMs: Date.now(),
        qaLastMs: null,
        coding: event.payload.coding,
        ocrPages: event.payload.pageCount,
      };
    }
    case "qaChunk": {
      if (!event.text) return state;
      return { ...state, qaStreaming: true, qaText: state.qaText + event.text };
    }
    case "qaComplete": {
      const { headline, detail, error } = event.payload;
      const isClear = !headline && !detail && !error;
      if (isClear) {
        return {
          ...state,
          qaStreaming: false,
          qaText: "",
          qaHeadline: "",
          qaDetail: "",
          qaError: null,
          qaStartedAtMs: null,
          qaLastMs: null,
        };
      }
      const elapsed = error
        ? null
        : state.qaStartedAtMs != null
          ? Math.max(0, Date.now() - state.qaStartedAtMs)
          : state.qaLastMs;
      return {
        ...state,
        qaStreaming: false,
        qaText: error ? "" : state.qaText,
        qaHeadline: headline,
        qaDetail: detail,
        qaError: error,
        qaStartedAtMs: null,
        qaLastMs: elapsed,
      };
    }
    case "capture": {
      const { dto, elapsedMs } = event;
      const image = dto.pngBase64.startsWith("data:")
        ? dto.pngBase64
        : `data:image/png;base64,${dto.pngBase64}`;
      return {
        ...state,
        lastCapture: image,
        captureWidth: dto.width,
        captureHeight: dto.height,
        captureLastMs: Math.max(0, elapsedMs),
      };
    }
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

    hydrate: ({ config, status, snapshot, interactive, overlayMode, screen, ocrText }) => {
      const current = get();
      const merged = mergePendingEvents(snapshot);
      const mergedScreen = mergePendingScreenEvents(
        screenStateFromSnapshot(screen, overlayMode, ocrText),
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
    applyOcrResult: (payload) => dispatchScreen({ type: "ocrResult", payload }),
    applyQaStarted: (pageCount, coding) =>
      dispatchScreen({ type: "qaStarted", payload: { pageCount, coding } }),
    applyQaChunk: (text) => dispatchScreen({ type: "qaChunk", text }),
    applyQaComplete: (payload) => dispatchScreen({ type: "qaComplete", payload }),
    applyCapture: (dto, elapsedMs) => dispatchScreen({ type: "capture", dto, elapsedMs }),
    applyScreenCoding: (coding) => set({ coding }),
    resetScreenSession: () =>
      set((state) => hiddenScreenState(state.overlayMode, state.cursor)),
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
