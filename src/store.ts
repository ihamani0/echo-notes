import { create } from "zustand";
import type {
  AppConfig,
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

export type ControlTab = "session" | "general" | "audio" | "overlay" | "advanced";

interface HydratePayload {
  config: AppConfig;
  status: SessionStatus;
  snapshot: SessionSnapshot | null;
  interactive: boolean;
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

export interface AppStore {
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

  return {
    ...initialState,

    hydrate: ({ config, status, snapshot, interactive }) => {
      const current = get();
      const merged = mergePendingEvents(snapshot);
      pendingEvents = [];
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
      });
    },

    finishHydration: (error) => {
      const merged = mergePendingEvents(null);
      pendingEvents = [];
      liveStatus = false;
      liveConfig = false;
      liveInteractive = false;
      set({ hydrated: true, hydrationError: error ?? null, ...merged });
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
