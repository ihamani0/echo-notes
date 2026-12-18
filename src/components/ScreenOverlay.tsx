import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import * as api from "../api";
import { prettyShortcut } from "../lib/format";
import { errorMessage } from "../lib/tauri";
import { useAppStore } from "../store";
import {
  DEFAULT_MODEL,
  DEFAULT_SCREEN_APPEND_HOTKEY,
  DEFAULT_SCREEN_CAPTURE_HOTKEY,
  type OcrWord,
} from "../types";
import { Icon, type IconName } from "./Icon";
import { ToastStack } from "./ToastStack";
import { Spinner, cx } from "./ui";

const CARD_OFFSET = 14;
const CARD_MARGIN = 8;

function compactShortcut(shortcut: string | undefined, fallback: string): string {
  const value = shortcut?.trim() ? shortcut.trim() : fallback;
  return prettyShortcut(value).replace(/\s*\+\s*/g, "+");
}

function formatLatency(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms) || ms < 0) return "—";
  return `${(ms / 1000).toFixed(1)}s`;
}

function nowMs(): number {
  return typeof performance !== "undefined" && typeof performance.now === "function"
    ? performance.now()
    : Date.now();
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

interface WordHighlightsProps {
  words: OcrWord[];
  basisWidth: number;
  basisHeight: number;
  left: number;
  top: number;
  width: number;
  height: number;
}

function WordHighlights({
  words,
  basisWidth,
  basisHeight,
  left,
  top,
  width,
  height,
}: WordHighlightsProps) {
  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute z-10"
      style={{ left, top, width, height }}
    >
      {words.map((word, index) => {
        if (!(word.w > 0) || !(word.h > 0)) return null;
        return (
          <div
            key={`${word.x}:${word.y}:${word.w}:${word.h}:${index}`}
            className="pointer-events-none absolute rounded-sm border border-indigo-500/35 bg-indigo-500/[0.08]"
            style={{
              left: `${(word.x / basisWidth) * 100}%`,
              top: `${(word.y / basisHeight) * 100}%`,
              width: `${(word.w / basisWidth) * 100}%`,
              height: `${(word.h / basisHeight) * 100}%`,
            }}
          />
        );
      })}
    </div>
  );
}

function AnswerCard() {
  const cursor = useAppStore((state) => state.cursor);
  const qaText = useAppStore((state) => state.qaText);
  const qaHeadline = useAppStore((state) => state.qaHeadline);
  const qaDetail = useAppStore((state) => state.qaDetail);
  const qaStreaming = useAppStore((state) => state.qaStreaming);
  const qaError = useAppStore((state) => state.qaError);
  const viewport = useViewportSize();

  const show = qaStreaming || Boolean(qaHeadline) || Boolean(qaDetail) || Boolean(qaError);
  const cardRef = useRef<HTMLDivElement>(null);
  const [cardSize, setCardSize] = useState({ width: 280, height: 100 });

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
  }, [show, qaStreaming, qaText, qaHeadline, qaDetail, qaError, viewport.width, viewport.height]);

  if (!show) return null;

  const maxLeft = Math.max(CARD_MARGIN, viewport.width - cardSize.width - CARD_MARGIN);
  const maxTop = Math.max(CARD_MARGIN, viewport.height - cardSize.height - CARD_MARGIN);
  const left = Math.min(Math.max(CARD_MARGIN, cursor.x + CARD_OFFSET), maxLeft);
  const top = Math.min(Math.max(CARD_MARGIN, cursor.y + CARD_OFFSET), maxTop);

  return (
    <div
      ref={cardRef}
      role={qaError ? "alert" : "status"}
      aria-live={qaStreaming ? "off" : qaError ? "assertive" : "polite"}
      className="pointer-events-none absolute z-20 w-max max-w-[280px] rounded-lg border border-indigo-500/40 bg-zinc-900/95 px-3 py-2 text-xs text-zinc-100 shadow-xl backdrop-blur"
      style={{ left, top }}
    >
      {qaError ? (
        <div className="flex items-start gap-1.5 text-rose-200">
          <Icon name="alert" className="mt-0.5 h-3.5 w-3.5 shrink-0 text-rose-300" />
          <p className="whitespace-pre-wrap break-words leading-relaxed">{qaError}</p>
        </div>
      ) : qaStreaming ? (
        <div>
          <div className="mb-1 flex items-center gap-1.5 text-[10px] font-medium uppercase tracking-[0.12em] text-indigo-200/75">
            <Spinner className="h-2.5 w-2.5" />
            Answer
          </div>
          <p className="whitespace-pre-wrap break-words leading-relaxed text-zinc-100">
            {qaText ? qaText.slice(0, 400) : "Reading the screen…"}
            <span
              aria-hidden="true"
              className="ml-0.5 inline-block h-3 w-0.5 animate-pulse bg-indigo-300 align-[-2px]"
            />
          </p>
        </div>
      ) : (
        <div className="space-y-1">
          {qaHeadline ? (
            <p className="font-semibold leading-snug text-indigo-300">{qaHeadline}</p>
          ) : null}
          {qaDetail ? (
            <p className="whitespace-pre-wrap break-words leading-relaxed text-zinc-300">
              {qaDetail}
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
  sublabel?: string;
  hint?: string;
  active?: boolean;
  pressed?: boolean;
  loading?: boolean;
  disabled?: boolean;
}

function BarButton({
  label,
  title,
  onClick,
  icon,
  sublabel,
  hint,
  active = false,
  pressed,
  loading = false,
  disabled = false,
}: BarButtonProps) {
  const hasMeta = Boolean(sublabel || hint);
  return (
    <button
      type="button"
      aria-label={label}
      aria-pressed={pressed}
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
      {hasMeta ? (
        <span className="mt-0.5 flex items-center gap-1 whitespace-nowrap font-mono text-[9px] leading-tight text-zinc-500">
          {sublabel ? <span>{sublabel}</span> : null}
          {sublabel && hint ? <span className="text-zinc-600">·</span> : null}
          {hint ? <span>{hint}</span> : null}
        </span>
      ) : null}
    </button>
  );
}

export function ScreenOverlay() {
  const config = useAppStore((state) => state.config);
  const lastCapture = useAppStore((state) => state.lastCapture);
  const captureWidth = useAppStore((state) => state.captureWidth);
  const captureHeight = useAppStore((state) => state.captureHeight);
  const ocrWords = useAppStore((state) => state.ocrWords);
  const ocrPages = useAppStore((state) => state.ocrPages);
  const coding = useAppStore((state) => state.coding);
  const qaStreaming = useAppStore((state) => state.qaStreaming);
  const qaLastMs = useAppStore((state) => state.qaLastMs);
  const captureLastMs = useAppStore((state) => state.captureLastMs);
  const setCursor = useAppStore((state) => state.setCursor);

  const viewport = useViewportSize();
  const [naturalSize, setNaturalSize] = useState({ width: 0, height: 0 });
  const [capturing, setCapturing] = useState(true);
  const [solving, setSolving] = useState<"solve" | "append" | null>(null);
  const [busyAction, setBusyAction] = useState<"coding" | "reset" | "exit" | null>(null);

  const mountedRef = useRef(true);
  const capturingRef = useRef(false);
  const solvingRef = useRef(false);
  const actionRef = useRef<"coding" | "reset" | "exit" | null>(null);

  const autoSolve = Boolean(config?.screen.autoSolve);
  const autoSolveRef = useRef(autoSolve);
  autoSolveRef.current = autoSolve;
  const fps = config?.screen.autoRefreshFps;

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  const captureFrame = useCallback(async (): Promise<boolean> => {
    if (capturingRef.current) return false;
    capturingRef.current = true;
    if (mountedRef.current) setCapturing(true);
    const started = nowMs();
    try {
      const dto = await api.captureScreen();
      if (!mountedRef.current) return false;
      useAppStore.getState().applyCapture(dto, nowMs() - started);
      return true;
    } catch (err) {
      if (mountedRef.current) useAppStore.getState().pushToast("error", errorMessage(err));
      return false;
    } finally {
      capturingRef.current = false;
      if (mountedRef.current) setCapturing(false);
    }
  }, []);

  const solve = useCallback(async (append: boolean): Promise<boolean> => {
    if (solvingRef.current) return false;
    solvingRef.current = true;
    if (mountedRef.current) setSolving(append ? "append" : "solve");
    try {
      await api.ocrAndSolve(append);
      return true;
    } catch (err) {
      if (mountedRef.current) useAppStore.getState().pushToast("error", errorMessage(err));
      return false;
    } finally {
      solvingRef.current = false;
      if (mountedRef.current) setSolving(null);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    const intervalMs = Math.max(
      100,
      1000 / (typeof fps === "number" && Number.isFinite(fps) && fps > 0 ? fps : 1),
    );

    const tick = async () => {
      if (cancelled) return;
      if (capturingRef.current || solvingRef.current) return;
      const captured = await captureFrame();
      if (cancelled || !captured) return;
      if (!autoSolveRef.current || solvingRef.current) return;
      if (useAppStore.getState().qaStreaming) return;
      await solve(false);
    };

    void tick();
    const id = window.setInterval(() => {
      void tick();
    }, intervalMs);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [fps, autoSolve, captureFrame, solve]);

  const runAction = useCallback(
    async (kind: "coding" | "reset" | "exit", action: () => Promise<void>) => {
      if (actionRef.current) return;
      actionRef.current = kind;
      if (mountedRef.current) setBusyAction(kind);
      try {
        await action();
      } catch (err) {
        if (mountedRef.current) useAppStore.getState().pushToast("error", errorMessage(err));
      } finally {
        actionRef.current = null;
        if (mountedRef.current) setBusyAction(null);
      }
    },
    [],
  );

  const handleCoding = () => {
    const next = !useAppStore.getState().coding;
    void runAction("coding", async () => {
      const applied = await api.setScreenCoding(next);
      useAppStore.getState().applyScreenCoding(applied);
    });
  };

  const handleSolve = () => {
    void solve(false);
  };

  const handleAppend = () => {
    void solve(true);
  };

  const handleReset = () => {
    void runAction("reset", async () => {
      await api.clearOcrBuffer();
      useAppStore.getState().resetScreenSession();
    });
  };

  const handleExit = () => {
    void runAction("exit", async () => {
      await api.setOverlayMode("notes");
      useAppStore.getState().applyOverlayMode("notes");
    });
  };

  const basisWidth = captureWidth > 0 ? captureWidth : naturalSize.width;
  const basisHeight = captureHeight > 0 ? captureHeight : naturalSize.height;

  let imageRect = { left: 0, top: 0, width: viewport.width, height: viewport.height };
  if (basisWidth > 0 && basisHeight > 0 && viewport.width > 0 && viewport.height > 0) {
    const aspect = basisWidth / basisHeight;
    const viewportAspect = viewport.width / viewport.height;
    if (viewportAspect > aspect) {
      const width = viewport.height * aspect;
      imageRect = { left: (viewport.width - width) / 2, top: 0, width, height: viewport.height };
    } else {
      const height = viewport.width / aspect;
      imageRect = { left: 0, top: (viewport.height - height) / 2, width: viewport.width, height };
    }
  }

  const highlightsEnabled = config?.screen.showWordHighlights !== false;
  const showHighlights = Boolean(
    highlightsEnabled &&
      lastCapture &&
      ocrWords.length > 0 &&
      basisWidth > 0 &&
      basisHeight > 0,
  );

  const model = config?.openaiModel.trim() || DEFAULT_MODEL;
  const solveShortcut = compactShortcut(
    config?.screen.captureHotkey,
    DEFAULT_SCREEN_CAPTURE_HOTKEY,
  );
  const appendShortcut = compactShortcut(
    config?.screen.appendHotkey,
    DEFAULT_SCREEN_APPEND_HOTKEY,
  );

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
          onLoad={(event) =>
            setNaturalSize({
              width: event.currentTarget.naturalWidth,
              height: event.currentTarget.naturalHeight,
            })
          }
          className="pointer-events-none absolute inset-0 h-full w-full select-none object-contain"
        />
      ) : null}

      {showHighlights ? (
        <WordHighlights
          words={ocrWords}
          basisWidth={basisWidth}
          basisHeight={basisHeight}
          left={imageRect.left}
          top={imageRect.top}
          width={imageRect.width}
          height={imageRect.height}
        />
      ) : null}

      {!lastCapture ? (
        <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center p-6">
          <div className="w-full max-w-md rounded-2xl border border-white/[0.08] bg-zinc-950/90 p-6 text-center shadow-2xl backdrop-blur-md">
            <span className="mx-auto flex h-11 w-11 items-center justify-center rounded-2xl border border-indigo-400/20 bg-indigo-500/[0.12] text-indigo-300">
              {capturing ? (
                <Spinner className="h-4 w-4" />
              ) : (
                <Icon name="monitor" className="h-5 w-5" />
              )}
            </span>
            <h1 className="mt-3 text-sm font-semibold tracking-tight text-zinc-100">
              Screen Assist
            </h1>
            <p className="mx-auto mt-1 max-w-sm text-xs leading-relaxed text-zinc-400">
              {capturing
                ? "Capturing the primary display…"
                : "Press Solve to capture the primary display, read its text, and stream an answer here. Use Add page to include another capture in the same answer."}
            </p>
            <div className="mt-4 flex flex-wrap items-center justify-center gap-2 text-[10px] text-zinc-500">
              <span className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.03] px-2 py-1">
                <Icon name="keyboard" className="h-3 w-3" />
                <span>Solve</span>
                <span className="font-mono text-zinc-400">{solveShortcut}</span>
              </span>
              <span className="inline-flex items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.03] px-2 py-1">
                <Icon name="keyboard" className="h-3 w-3" />
                <span>Add page</span>
                <span className="font-mono text-zinc-400">{appendShortcut}</span>
              </span>
            </div>
          </div>
        </div>
      ) : null}

      <div className="pointer-events-none fixed left-4 top-4 z-30 flex items-center gap-2 rounded-lg border border-white/10 bg-zinc-900/90 px-2.5 py-1.5 text-[11px] text-zinc-200 shadow-lg backdrop-blur">
        <Icon name="monitor" className="h-3.5 w-3.5 text-indigo-300" />
        <span className="font-medium">Screen Assist</span>
        <span className="h-3 w-px bg-white/10" />
        <span className="tabular-nums text-zinc-400">
          {ocrPages} {ocrPages === 1 ? "page" : "pages"}
        </span>
      </div>

      <AnswerCard />

      <div
        aria-label="Screen Assist controls"
        className="fixed bottom-3 left-1/2 z-30 flex -translate-x-1/2 items-stretch gap-2 rounded-xl border border-white/10 bg-zinc-900/95 px-2 py-2 shadow-2xl backdrop-blur"
      >
        <BarButton
          label="Coding"
          icon="sparkles"
          sublabel={coding ? "On" : "Off"}
          active={coding}
          pressed={coding}
          loading={busyAction === "coding"}
          disabled={busyAction !== null && busyAction !== "coding"}
          title="Toggle Coding mode for code-focused answers"
          onClick={handleCoding}
        />
        <BarButton
          label="Solve"
          icon="eye"
          sublabel={model}
          hint={solveShortcut}
          active={qaStreaming || solving === "solve"}
          loading={solving === "solve"}
          title="Capture the primary display and stream a fresh answer"
          onClick={handleSolve}
        />
        <BarButton
          label="Add page"
          icon="layers"
          sublabel={`+${ocrPages}`}
          hint={appendShortcut}
          active={solving === "append"}
          loading={solving === "append"}
          title="Capture another page and include it in the answer"
          onClick={handleAppend}
        />
        <BarButton
          label="Reset"
          icon="reset"
          loading={busyAction === "reset"}
          disabled={busyAction !== null && busyAction !== "reset"}
          title="Clear captured pages, recognized text, and the answer"
          onClick={handleReset}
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
        aria-label={`Latency: capture ${formatLatency(captureLastMs)}, answer ${formatLatency(qaLastMs)}`}
        className="pointer-events-none fixed bottom-5 right-4 z-30 font-mono text-[10px] tabular-nums text-zinc-400"
      >
        {`${formatLatency(captureLastMs)} / ${formatLatency(qaLastMs)}`}
      </div>

      <ToastStack variant="overlay" />
    </div>
  );
}
