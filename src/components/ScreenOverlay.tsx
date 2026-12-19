import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react";
import * as api from "../api";
import { prettyShortcut } from "../lib/format";
import { errorMessage } from "../lib/tauri";
import { useAppStore } from "../store";
import {
  DEFAULT_MODEL,
  DEFAULT_SCREEN_CAPTURE_HOTKEY,
  DEFAULT_SCREEN_FRAME_HOTKEY,
  DEFAULT_SCREEN_LOOP_HOTKEY,
  DEFAULT_SCREEN_MODE_HOTKEY,
} from "../types";
import { Icon, type IconName } from "./Icon";
import { ToastStack } from "./ToastStack";
import { Spinner, cx } from "./ui";

const CARD_OFFSET = 14;
const CARD_MARGIN = 8;
const PREVIEW_MAX = 400;

function compactShortcut(shortcut: string | undefined, fallback: string): string {
  const value = shortcut?.trim() ? shortcut.trim() : fallback;
  return prettyShortcut(value).replace(/\s*\+\s*/g, "+");
}

function formatLatency(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms) || ms < 0) return "—";
  return `${(ms / 1000).toFixed(1)}s`;
}

function useViewportSize() {
  const [size, setSize] = useState(() => ({
    width: typeof window === "undefined" ? 1280 : window.innerWidth,
    height: typeof window === "undefined" ? 720 : window.innerHeight,
  }));

  useEffect(() => {
    const update = () => setSize({ width: window.innerWidth, height: window.innerHeight });
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);

  return size;
}

interface AnswerCardProps {
  showDragHandle: boolean;
}

function AnswerCard({ showDragHandle }: AnswerCardProps) {
  const cursor = useAppStore((state) => state.cursor);
  const visionText = useAppStore((state) => state.visionText);
  const visionHeadline = useAppStore((state) => state.visionHeadline);
  const visionDetail = useAppStore((state) => state.visionDetail);
  const visionStreaming = useAppStore((state) => state.visionStreaming);
  const visionError = useAppStore((state) => state.visionError);
  const viewport = useViewportSize();

  const show =
    visionStreaming || Boolean(visionHeadline) || Boolean(visionDetail) || Boolean(visionError);
  const cardRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<{ dx: number; dy: number } | null>(null);
  const [cardSize, setCardSize] = useState({ width: 280, height: 100 });
  const [pinned, setPinned] = useState<{ x: number; y: number } | null>(null);

  useLayoutEffect(() => {
    if (!show) return;
    const element = cardRef.current;
    if (!element) return;

    const measure = () => {
      const rect = element.getBoundingClientRect();
      setCardSize((previous) =>
        Math.abs(previous.width - rect.width) < 0.5 &&
        Math.abs(previous.height - rect.height) < 0.5
          ? previous
          : { width: rect.width, height: rect.height },
      );
    };

    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [show, visionStreaming, visionText, visionHeadline, visionDetail, visionError, viewport.width, viewport.height]);

  useEffect(() => {
    if (!show) setPinned(null);
  }, [show]);

  if (!show) return null;

  const maxLeft = Math.max(CARD_MARGIN, viewport.width - cardSize.width - CARD_MARGIN);
  const maxTop = Math.max(CARD_MARGIN, viewport.height - cardSize.height - CARD_MARGIN);
  const desired = pinned ?? { x: cursor.x + CARD_OFFSET, y: cursor.y + CARD_OFFSET };
  const left = Math.min(Math.max(CARD_MARGIN, desired.x), maxLeft);
  const top = Math.min(Math.max(CARD_MARGIN, desired.y), maxTop);

  const onHandlePointerDown = (event: ReactPointerEvent<HTMLButtonElement>) => {
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    dragRef.current = { dx: event.clientX - left, dy: event.clientY - top };
    void api.enableDragHandle().catch(() => undefined);
  };

  const onHandlePointerMove = (event: ReactPointerEvent<HTMLButtonElement>) => {
    if (!dragRef.current) return;
    setPinned({
      x: event.clientX - dragRef.current.dx,
      y: event.clientY - dragRef.current.dy,
    });
  };

  const endDrag = (event: ReactPointerEvent<HTMLButtonElement>) => {
    if (!dragRef.current) return;
    dragRef.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    void api.disableDragHandle().catch(() => undefined);
  };

  return (
    <div
      ref={cardRef}
      role={visionError ? "alert" : "status"}
      aria-live={visionStreaming ? "off" : visionError ? "assertive" : "polite"}
      className="pointer-events-none absolute z-20 w-max max-w-[320px] rounded-lg border border-indigo-500/40 bg-zinc-900/95 px-3 py-2 text-xs text-zinc-100 shadow-xl backdrop-blur"
      style={{ left, top }}
    >
      {showDragHandle ? (
        <button
          type="button"
          aria-label="Drag answer card (double-click to follow the cursor again)"
          title="Drag to move the card · double-click to make it follow the cursor again"
          onPointerDown={onHandlePointerDown}
          onPointerMove={onHandlePointerMove}
          onPointerUp={endDrag}
          onPointerCancel={endDrag}
          onDoubleClick={(event) => {
            event.stopPropagation();
            setPinned(null);
          }}
          className="pointer-events-auto absolute right-1 top-1 flex h-6 w-6 cursor-grab touch-none items-center justify-center rounded-md text-zinc-500 transition hover:bg-white/[0.08] hover:text-zinc-200 active:cursor-grabbing"
        >
          <span className="grid grid-cols-2 gap-[2px]" aria-hidden="true">
            <span className="h-[3px] w-[3px] rounded-full bg-current" />
            <span className="h-[3px] w-[3px] rounded-full bg-current" />
            <span className="h-[3px] w-[3px] rounded-full bg-current" />
            <span className="h-[3px] w-[3px] rounded-full bg-current" />
          </span>
        </button>
      ) : null}

      {visionError ? (
        <div className="flex items-start gap-1.5 pr-5 text-rose-200">
          <Icon name="alert" className="mt-0.5 h-3.5 w-3.5 shrink-0 text-rose-300" />
          <p className="whitespace-pre-wrap break-words leading-relaxed">{visionError}</p>
        </div>
      ) : visionStreaming ? (
        <div>
          <div className="mb-1 flex items-center gap-1.5 pr-5 text-[10px] font-medium uppercase tracking-[0.12em] text-indigo-200/75">
            <Spinner className="h-2.5 w-2.5" />
            Reading the screen
          </div>
          <p className="whitespace-pre-wrap break-words leading-relaxed text-zinc-100">
            {visionText ? visionText.slice(0, PREVIEW_MAX) : "Sending the capture to the vision model…"}
            <span
              aria-hidden="true"
              className="ml-0.5 inline-block h-3 w-0.5 animate-pulse bg-indigo-300 align-[-2px]"
            />
          </p>
        </div>
      ) : (
        <div className="space-y-1 pr-4">
          {visionHeadline ? (
            <p className="font-semibold leading-snug text-indigo-300">{visionHeadline}</p>
          ) : null}
          {visionDetail ? (
            <p className="whitespace-pre-wrap break-words leading-relaxed text-zinc-300">
              {visionDetail}
            </p>
          ) : null}
        </div>
      )}
    </div>
  );
}

interface BarButtonProps {
  label: string;
  title: string;
  onClick: () => void;
  icon?: IconName;
  hint?: string;
  active?: boolean;
  loading?: boolean;
  disabled?: boolean;
}

function BarButton({
  label,
  title,
  onClick,
  icon,
  hint,
  active = false,
  loading = false,
  disabled = false,
}: BarButtonProps) {
  return (
    <button
      type="button"
      aria-label={label}
      title={title}
      disabled={disabled || loading}
      onClick={onClick}
      className={cx(
        "flex min-w-[68px] flex-col items-center justify-center rounded-lg border px-3 py-1.5 text-xs transition",
        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70",
        active
          ? "border-indigo-500/40 bg-indigo-500/20 text-indigo-200"
          : "border-transparent text-zinc-200 hover:bg-white/[0.07] hover:text-white",
        (disabled || loading) && "cursor-wait opacity-60",
      )}
    >
      <span className="flex items-center gap-1.5 whitespace-nowrap font-medium">
        {loading ? (
          <Spinner className="h-3 w-3" />
        ) : icon ? (
          <Icon name={icon} className="h-3.5 w-3.5" />
        ) : null}
        {label}
      </span>
      {hint ? (
        <span className="mt-0.5 whitespace-nowrap font-mono text-[9px] leading-tight text-zinc-500">
          {hint}
        </span>
      ) : null}
    </button>
  );
}

type OverlayAction = "solve" | "capture" | "loop" | "reset" | "exit" | "click-through";

export function ScreenOverlay() {
  const config = useAppStore((state) => state.config);
  const lastCapture = useAppStore((state) => state.lastCapture);
  const captureWidth = useAppStore((state) => state.captureWidth);
  const captureHeight = useAppStore((state) => state.captureHeight);
  const captureLastMs = useAppStore((state) => state.captureLastMs);
  const loopActive = useAppStore((state) => state.loopActive);
  const visionStreaming = useAppStore((state) => state.visionStreaming);
  const visionLastMs = useAppStore((state) => state.visionLastMs);
  const setCursor = useAppStore((state) => state.setCursor);
  const pushToast = useAppStore((state) => state.pushToast);

  const [busyAction, setBusyAction] = useState<OverlayAction | null>(null);
  const actionRef = useRef<OverlayAction | null>(null);

  const runAction = useCallback(
    async (kind: OverlayAction, action: () => Promise<void>) => {
      if (actionRef.current) return;
      actionRef.current = kind;
      setBusyAction(kind);
      try {
        await action();
      } catch (err) {
        useAppStore.getState().pushToast("error", errorMessage(err));
      } finally {
        actionRef.current = null;
        setBusyAction(null);
      }
    },
    [],
  );

  const handleSolve = useCallback(() => {
    void runAction("solve", () => api.captureAndSolve());
  }, [runAction]);

  const handleCapture = useCallback(() => {
    void runAction("capture", () => api.captureFrameOnly());
  }, [runAction]);

  const handleLoop = useCallback(() => {
    void runAction("loop", async () => {
      await api.toggleScreenLoop();
    });
  }, [runAction]);

  const handleReset = useCallback(() => {
    void runAction("reset", async () => {
      await api.screenReset();
      useAppStore.getState().resetScreenSession();
    });
  }, [runAction]);

  const handleExit = useCallback(() => {
    void runAction("exit", async () => {
      await api.setOverlayMode("notes");
      useAppStore.getState().applyOverlayMode("notes");
    });
  }, [runAction]);

  const handleClickThrough = useCallback(() => {
    void runAction("click-through", async () => {
      await api.setClickThrough(true);
      useAppStore.getState().applyInteractive(false);
      pushToast(
        "info",
        "Click-through is on. Use the tray menu (Allow Overlay Mouse Input) to restore the controls.",
      );
    });
  }, [runAction, pushToast]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const key = event.key.toLowerCase();
      if (key === "escape") {
        event.preventDefault();
        handleExit();
      } else if (key === "q") {
        event.preventDefault();
        handleSolve();
      } else if (key === "w") {
        event.preventDefault();
        handleCapture();
      } else if (key === "l") {
        event.preventDefault();
        handleLoop();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleCapture, handleExit, handleLoop, handleSolve]);

  const solveShortcut = compactShortcut(
    config?.screen.captureHotkey,
    DEFAULT_SCREEN_CAPTURE_HOTKEY,
  );
  const captureShortcut = compactShortcut(config?.screen.frameHotkey, DEFAULT_SCREEN_FRAME_HOTKEY);
  const loopShortcut = compactShortcut(config?.screen.loopHotkey, DEFAULT_SCREEN_LOOP_HOTKEY);
  const modeShortcut = compactShortcut(config?.screen.modeHotkey, DEFAULT_SCREEN_MODE_HOTKEY);
  const model = config?.screen.visionModel.trim() || DEFAULT_MODEL;
  const showDragHandle = config?.screen.showDragHandle !== false;

  return (
    <div
      className="fixed inset-0 overflow-hidden bg-[rgba(10,10,14,0.35)] backdrop-blur-sm"
      onMouseMove={(event) => setCursor({ x: event.clientX, y: event.clientY })}
    >
      {lastCapture ? (
        <img
          src={lastCapture}
          alt=""
          aria-hidden="true"
          draggable={false}
          className="pointer-events-none absolute inset-0 h-full w-full select-none object-contain"
        />
      ) : (
        <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center p-6">
          <div className="w-full max-w-md rounded-2xl border border-white/[0.08] bg-zinc-950/90 p-6 text-center shadow-2xl backdrop-blur-md">
            <span className="mx-auto flex h-11 w-11 items-center justify-center rounded-2xl border border-indigo-400/20 bg-indigo-500/[0.12] text-indigo-300">
              <Icon name="monitor" className="h-5 w-5" />
            </span>
            <h1 className="mt-3 text-sm font-semibold tracking-tight text-zinc-100">
              Screen Assist
            </h1>
            <p className="mx-auto mt-1 max-w-sm text-xs leading-relaxed text-zinc-400">
              Press Solve to capture the primary display and stream an answer here. Loop keeps
              watching the screen and answers again whenever the frame changes.
            </p>
            <div className="mt-4 flex flex-wrap items-center justify-center gap-2 text-[10px] text-zinc-500">
              <span className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.03] px-2 py-1">
                <Icon name="keyboard" className="h-3 w-3" />
                <span>Solve</span>
                <span className="font-mono text-zinc-400">{solveShortcut}</span>
              </span>
              <span className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.03] px-2 py-1">
                <Icon name="keyboard" className="h-3 w-3" />
                <span>Capture</span>
                <span className="font-mono text-zinc-400">{captureShortcut}</span>
              </span>
              <span className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.03] px-2 py-1">
                <Icon name="keyboard" className="h-3 w-3" />
                <span>Loop</span>
                <span className="font-mono text-zinc-400">{loopShortcut}</span>
              </span>
              <span className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.03] px-2 py-1">
                <Icon name="keyboard" className="h-3 w-3" />
                <span>Switch mode</span>
                <span className="font-mono text-zinc-400">{modeShortcut}</span>
              </span>
            </div>
          </div>
        </div>
      )}

      <div className="pointer-events-none fixed left-4 top-4 z-30 flex items-center gap-2 rounded-lg border border-white/10 bg-zinc-900/90 px-2.5 py-1.5 text-[11px] text-zinc-200 shadow-lg backdrop-blur">
        {lastCapture ? (
          <img
            src={lastCapture}
            alt=""
            aria-hidden="true"
            draggable={false}
            className="h-8 w-14 rounded border border-white/10 object-cover"
          />
        ) : (
          <span className="flex h-8 w-14 items-center justify-center rounded border border-white/10 bg-white/[0.04] text-zinc-500">
            <Icon name="monitor" className="h-3.5 w-3.5" />
          </span>
        )}
        <div className="flex flex-col">
          <span className="font-medium leading-tight">Screen Assist</span>
          <span className="text-[10px] leading-tight text-zinc-400">
            {captureWidth > 0 && captureHeight > 0
              ? `${captureWidth}×${captureHeight}`
              : "No capture yet"}
            {loopActive ? " · Loop on" : ""}
          </span>
        </div>
      </div>

      <AnswerCard showDragHandle={showDragHandle} />

      <div
        aria-label="Screen Assist controls"
        className="fixed bottom-3 left-1/2 z-30 flex -translate-x-1/2 items-stretch gap-2 rounded-xl border border-white/10 bg-zinc-900/95 px-2 py-2 shadow-2xl backdrop-blur"
      >
        <BarButton
          label="Solve"
          icon="eye"
          hint={solveShortcut}
          active={visionStreaming || busyAction === "solve"}
          loading={busyAction === "solve"}
          disabled={busyAction !== null && busyAction !== "solve"}
          title={`Capture the primary display and stream a fresh answer (${model})`}
          onClick={handleSolve}
        />
        <BarButton
          label="Capture"
          icon="monitor"
          hint={captureShortcut}
          loading={busyAction === "capture"}
          disabled={busyAction !== null && busyAction !== "capture"}
          title="Capture the primary display without calling the vision model"
          onClick={handleCapture}
        />
        <BarButton
          label="Loop"
          icon="refresh"
          hint={loopShortcut}
          active={loopActive}
          loading={busyAction === "loop"}
          disabled={busyAction !== null && busyAction !== "loop"}
          title="Periodically capture, skip unchanged frames, and answer when the screen changes"
          onClick={handleLoop}
        />
        <BarButton
          label="Reset"
          icon="reset"
          loading={busyAction === "reset"}
          disabled={busyAction !== null && busyAction !== "reset"}
          title="Clear the captured frame, current answer, and stop the loop"
          onClick={handleReset}
        />
        <BarButton
          label="Click-through"
          icon="unlock"
          loading={busyAction === "click-through"}
          disabled={busyAction !== null && busyAction !== "click-through"}
          title="Let clicks pass through the overlay; restore from the tray menu"
          onClick={handleClickThrough}
        />
        <BarButton
          label="Exit"
          icon="x"
          loading={busyAction === "exit"}
          disabled={busyAction !== null && busyAction !== "exit"}
          title="Leave Screen Assist and restore the notes overlay"
          onClick={handleExit}
        />
      </div>

      <div
        title="Last capture / last answer latency"
        aria-label={`Latency: capture ${formatLatency(captureLastMs)}, answer ${formatLatency(visionLastMs)}`}
        className="pointer-events-none fixed bottom-5 right-4 z-30 font-mono text-[10px] tabular-nums text-zinc-400"
      >
        {`${formatLatency(captureLastMs)} / ${formatLatency(visionLastMs)}`}
      </div>

      <ToastStack variant="overlay" />
    </div>
  );
}
