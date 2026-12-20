import { useCallback, useEffect, useRef, useState } from "react";
import * as api from "../api";
import { prettyShortcut } from "../lib/format";
import { errorMessage } from "../lib/tauri";
import { useAppStore } from "../store";
import {
  DEFAULT_PAGES_MAX,
  DEFAULT_SCREEN_ADD_PAGE_HOTKEY,
  DEFAULT_SCREEN_CAPTURE_HOTKEY,
  DEFAULT_SCREEN_SOLVE_HOTKEY,
  DEFAULT_VISION_MODEL,
  VISION_MODEL_CYCLE,
} from "../types";
import { Icon, type IconName } from "./Icon";
import { MarkdownLite } from "./MarkdownLite";
import { ToastStack } from "./ToastStack";
import { Spinner, cx } from "./ui";

type CardAction = "solve" | "add" | "reset" | "exit" | "model" | "remove";

function compactShortcut(shortcut: string | undefined, fallback: string): string {
  const value = shortcut?.trim() ? shortcut.trim() : fallback;
  return prettyShortcut(value).replace(/\s*\+\s*/g, "+");
}

interface FooterButtonProps {
  label: string;
  title: string;
  icon: IconName;
  onClick: () => void;
  loading?: boolean;
  disabled?: boolean;
  active?: boolean;
}

function FooterButton({
  label,
  title,
  icon,
  onClick,
  loading = false,
  disabled = false,
  active = false,
}: FooterButtonProps) {
  return (
    <button
      type="button"
      aria-label={label}
      title={title}
      disabled={disabled || loading}
      onClick={onClick}
      className={cx(
        "flex h-7 shrink-0 items-center justify-center gap-1 whitespace-nowrap rounded-lg border border-transparent px-1.5 text-[10.5px] font-medium transition",
        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70",
        active
          ? "border-indigo-500/40 bg-indigo-500/20 text-indigo-200"
          : "text-zinc-300 hover:bg-white/[0.07] hover:text-white",
        (disabled || loading) &&
          "cursor-not-allowed opacity-40 hover:bg-transparent hover:text-zinc-300",
      )}
    >
      {loading ? (
        <Spinner className="h-3 w-3" />
      ) : (
        <Icon name={icon} className="h-3 w-3 shrink-0" />
      )}
      <span>{label}</span>
    </button>
  );
}

function ShortcutHint({ keys, label }: { keys: string; label: string }) {
  return (
    <div className="flex min-w-0 flex-col items-center gap-0.5 rounded-lg border border-white/[0.06] bg-white/[0.03] px-1 py-1.5">
      <span className="max-w-full truncate font-mono text-[10px] font-medium leading-none text-indigo-200/90">
        {keys}
      </span>
      <span className="max-w-full truncate text-[10px] leading-none text-zinc-500">{label}</span>
    </div>
  );
}

export function ScreenOverlay() {
  const config = useAppStore((state) => state.config);
  const hovered = useAppStore((state) => state.hovered);
  const pagesCount = useAppStore((state) => state.pagesCount);
  const pageThumbs = useAppStore((state) => state.pageThumbs);
  const captureThumb = useAppStore((state) => state.captureThumb);
  const visionText = useAppStore((state) => state.visionText);
  const visionFullText = useAppStore((state) => state.visionFullText);
  const visionHeadline = useAppStore((state) => state.visionHeadline);
  const visionDetail = useAppStore((state) => state.visionDetail);
  const visionStreaming = useAppStore((state) => state.visionStreaming);
  const visionError = useAppStore((state) => state.visionError);
  const loopActive = useAppStore((state) => state.loopActive);

  const [busyAction, setBusyAction] = useState<CardAction | null>(null);
  const actionRef = useRef<CardAction | null>(null);
  const [pagesOpen, setPagesOpen] = useState(false);
  const pagesRef = useRef<HTMLDivElement>(null);

  const runAction = useCallback(
    async (kind: CardAction, action: () => Promise<void>) => {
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
    void runAction("solve", () => api.solvePages());
  }, [runAction]);

  const handleAddPage = useCallback(() => {
    void runAction("add", () => api.addPage());
  }, [runAction]);

  const handleReset = useCallback(() => {
    setPagesOpen(false);
    void runAction("reset", () => api.resetPages());
  }, [runAction]);

  const handleExit = useCallback(() => {
    setPagesOpen(false);
    void runAction("exit", async () => {
      await api.exitScreenMode();
      useAppStore.getState().applyOverlayMode("notes");
    });
  }, [runAction]);

  const handleRemovePage = useCallback(
    (index: number) => {
      void runAction("remove", () => api.removePage(index));
    },
    [runAction],
  );

  const handleCycleModel = useCallback(() => {
    void runAction("model", async () => {
      const current = useAppStore.getState().config;
      if (!current) return;
      const active = current.screen.visionModel.trim() || DEFAULT_VISION_MODEL;
      const index = VISION_MODEL_CYCLE.indexOf(active);
      const next = VISION_MODEL_CYCLE[(index + 1) % VISION_MODEL_CYCLE.length];
      const saved = await api.saveConfig({
        ...current,
        screen: { ...current.screen, visionModel: next },
      });
      useAppStore.getState().applyConfig(saved);
    });
  }, [runAction]);

  // Close the Pages popover when the cursor leaves the card or the overlay is hidden.
  useEffect(() => {
    if (!hovered) setPagesOpen(false);
  }, [hovered]);

  // Close the Pages popover when clicking anywhere outside it.
  useEffect(() => {
    if (!pagesOpen) return;
    const onPointerDown = (event: PointerEvent) => {
      if (pagesRef.current && !pagesRef.current.contains(event.target as Node)) {
        setPagesOpen(false);
      }
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    return () => window.removeEventListener("pointerdown", onPointerDown, true);
  }, [pagesOpen]);

  const pagesMax = config?.screen.pagesMax ?? DEFAULT_PAGES_MAX;
  const captureShortcut = compactShortcut(
    config?.screen.captureHotkey,
    DEFAULT_SCREEN_CAPTURE_HOTKEY,
  );
  const addPageShortcut = compactShortcut(
    config?.screen.addPageHotkey,
    DEFAULT_SCREEN_ADD_PAGE_HOTKEY,
  );
  const solveShortcut = compactShortcut(config?.screen.solveHotkey, DEFAULT_SCREEN_SOLVE_HOTKEY);
  const model = config?.screen.visionModel.trim() || DEFAULT_VISION_MODEL;
  const pagesFull = pagesCount >= pagesMax;
  const showFooter = hovered || visionStreaming || busyAction !== null;

  let dotClass = "bg-zinc-500";
  let dotTitle = "Ready";
  if (visionStreaming) {
    dotClass = "animate-pulse bg-indigo-400";
    dotTitle = "Reading the screen";
  } else if (visionError) {
    dotClass = "bg-rose-400";
    dotTitle = "Needs attention";
  } else if (loopActive) {
    dotClass = "bg-emerald-400";
    dotTitle = "Screen loop on";
  }

  return (
    <div className="pointer-events-none flex h-screen w-screen items-end justify-end bg-transparent p-2">
      <section
        aria-label="Screen Assist"
        className={cx(
          "relative flex h-full w-full flex-col overflow-hidden rounded-2xl border bg-[rgba(10,10,14,0.93)] shadow-[0_24px_60px_-20px_rgba(0,0,0,0.85)] backdrop-blur-md transition-colors duration-150",
          hovered
            ? "pointer-events-auto border-indigo-400/45 ring-1 ring-indigo-400/20"
            : "pointer-events-none border-white/[0.09]",
        )}
      >
        <header
          data-tauri-drag-region
          className="flex shrink-0 cursor-grab items-center gap-1.5 border-b border-white/[0.07] px-2.5 py-2 active:cursor-grabbing"
        >
          <span
            data-tauri-drag-region
            className="flex h-6 w-6 shrink-0 items-center justify-center overflow-hidden rounded-md border border-white/10 bg-white/[0.04]"
          >
            {captureThumb ? (
              <img
                src={captureThumb}
                alt=""
                aria-hidden="true"
                draggable={false}
                className="pointer-events-none h-full w-full select-none object-cover"
              />
            ) : (
              <Icon name="monitor" className="pointer-events-none h-3 w-3 text-indigo-300" />
            )}
          </span>
          <span
            data-tauri-drag-region
            title={dotTitle}
            aria-hidden="true"
            className={cx("h-1.5 w-1.5 shrink-0 rounded-full", dotClass)}
          />
          <span
            data-tauri-drag-region
            className="min-w-0 flex-1 truncate text-[11px] font-semibold tracking-tight text-zinc-100"
          >
            Screen Assist
          </span>
          <span
            data-tauri-drag-region
            title={`Vision model: ${model}`}
            className="max-w-[92px] shrink-0 truncate rounded-md border border-white/[0.08] bg-white/[0.04] px-1.5 py-0.5 font-mono text-[9.5px] leading-tight text-zinc-400"
          >
            {model}
          </span>
          <div ref={pagesRef} className="relative shrink-0">
            <button
              type="button"
              aria-expanded={pagesOpen}
              aria-label={`Pages ${pagesCount} of ${pagesMax}`}
              title="Pages — click to view or remove pages"
              onClick={() => setPagesOpen((open) => !open)}
              className={cx(
                "flex h-6 items-center gap-1 rounded-md border px-1.5 text-[10px] font-medium transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70",
                pagesCount > 0
                  ? "border-indigo-400/30 bg-indigo-500/15 text-indigo-200 hover:bg-indigo-500/25"
                  : "border-white/[0.08] bg-white/[0.04] text-zinc-400 hover:bg-white/[0.08] hover:text-zinc-200",
              )}
            >
              <span>Pages</span>
              <span className="font-mono tabular-nums">
                {pagesCount}/{pagesMax}
              </span>
            </button>
            {pagesOpen ? (
              <div className="absolute right-0 top-8 z-30 w-[224px] rounded-xl border border-white/10 bg-[#121218f7] p-2 shadow-2xl backdrop-blur-md">
                <div className="mb-1.5 flex items-center justify-between px-0.5">
                  <span className="text-[10px] font-semibold uppercase tracking-[0.12em] text-zinc-400">
                    Pages
                  </span>
                  <button
                    type="button"
                    aria-label="Close pages"
                    onClick={() => setPagesOpen(false)}
                    className="flex h-4 w-4 items-center justify-center rounded text-zinc-500 transition hover:bg-white/10 hover:text-zinc-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70"
                  >
                    <Icon name="x" className="h-3 w-3" />
                  </button>
                </div>
                {pageThumbs.length === 0 ? (
                  <p className="px-0.5 py-1 text-[10.5px] leading-relaxed text-zinc-500">
                    No pages yet. Use Add page or press{" "}
                    <span className="font-mono text-zinc-300">{addPageShortcut}</span> to capture
                    the screen.
                  </p>
                ) : (
                  <div className="scroll-slim grid max-h-[124px] grid-cols-3 gap-1.5 overflow-y-auto pr-0.5">
                    {pageThumbs.map((thumb, index) => (
                      <div
                        key={index}
                        className="relative aspect-video overflow-hidden rounded-md border border-white/10 bg-black/40"
                      >
                        <img
                          src={thumb}
                          alt={`Page ${index + 1}`}
                          draggable={false}
                          className="h-full w-full select-none object-cover"
                        />
                        <span className="absolute left-1 top-1 rounded bg-black/70 px-1 font-mono text-[9px] leading-tight text-zinc-200">
                          {index + 1}
                        </span>
                        <button
                          type="button"
                          aria-label={`Remove page ${index + 1}`}
                          title={`Remove page ${index + 1}`}
                          disabled={busyAction !== null}
                          onClick={() => handleRemovePage(index)}
                          className="absolute right-1 top-1 flex h-4 w-4 items-center justify-center rounded bg-black/75 text-zinc-300 transition hover:bg-rose-500/90 hover:text-white focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-rose-300/70 disabled:opacity-50"
                        >
                          <Icon name="x" className="h-2.5 w-2.5" />
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            ) : null}
          </div>
          <button
            type="button"
            aria-label="Exit Screen Assist"
            title="Exit Screen Assist and restore the notes overlay"
            onClick={handleExit}
            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-zinc-400 transition hover:bg-white/[0.08] hover:text-zinc-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70"
          >
            <Icon name="x" className="h-3.5 w-3.5" />
          </button>
        </header>

        <div className="scroll-slim min-h-0 flex-1 select-text overflow-y-auto px-3 py-2">
          {visionError ? (
            <div
              role="alert"
              className="flex items-start gap-2 rounded-lg border border-rose-400/25 bg-rose-500/[0.10] px-2.5 py-2 text-[11px] leading-relaxed text-rose-100/90"
            >
              <Icon name="alert" className="mt-0.5 h-3.5 w-3.5 shrink-0 text-rose-300" />
              <p className="min-w-0 flex-1 whitespace-pre-wrap break-words">{visionError}</p>
            </div>
          ) : visionStreaming ? (
            <div>
              <div className="mb-1 flex items-center gap-1.5 text-[10px] font-medium uppercase tracking-[0.12em] text-indigo-200/75">
                <Spinner className="h-2.5 w-2.5" />
                {pagesCount > 1 ? `Reading ${pagesCount} pages` : "Reading the screen"}
              </div>
              {visionText ? (
                <MarkdownLite compact streaming markdown={visionText} className="text-zinc-100" />
              ) : (
                <p className="flex items-center gap-1 text-[11px] text-zinc-400">
                  Sending the capture to the vision model
                  <span className="md-caret" aria-hidden="true" />
                </p>
              )}
            </div>
          ) : visionFullText ? (
            <MarkdownLite compact markdown={visionFullText} className="text-zinc-100" />
          ) : visionHeadline || visionDetail ? (
            <div className="space-y-1">
              {visionHeadline ? (
                <p className="text-xs font-semibold leading-snug text-indigo-300">
                  {visionHeadline}
                </p>
              ) : null}
              {visionDetail ? (
                <p className="whitespace-pre-wrap break-words text-[11px] leading-relaxed text-zinc-300">
                  {visionDetail}
                </p>
              ) : null}
            </div>
          ) : (
            <div className="flex h-full flex-col justify-center gap-1.5">
              <div className="grid grid-cols-3 gap-1.5">
                <ShortcutHint keys={captureShortcut} label="Capture & solve" />
                <ShortcutHint keys={addPageShortcut} label="Add page" />
                <ShortcutHint keys={solveShortcut} label="Solve pages" />
              </div>
              <p className="truncate text-center text-[10px] leading-tight text-zinc-500">
                Hover to interact · drag the header to move
              </p>
            </div>
          )}
        </div>

        <footer
          aria-label="Screen Assist controls"
          className={cx(
            "flex shrink-0 items-center justify-between gap-0.5 border-t border-white/[0.07] px-2 py-1.5 transition-opacity duration-150",
            showFooter ? "opacity-100" : "pointer-events-none opacity-0",
          )}
        >
          <FooterButton
            label="Model"
            title={`Vision model: ${model} — click to switch`}
            icon="sliders"
            loading={busyAction === "model"}
            disabled={busyAction !== null && busyAction !== "model"}
            onClick={handleCycleModel}
          />
          <FooterButton
            label="Solve"
            title={
              pagesCount === 0
                ? "Capture a page first"
                : `Ask the vision model about the current pages (${solveShortcut})`
            }
            icon="eye"
            active={visionStreaming || busyAction === "solve"}
            loading={busyAction === "solve"}
            disabled={(busyAction !== null && busyAction !== "solve") || pagesCount === 0}
            onClick={handleSolve}
          />
          <FooterButton
            label="Add page"
            title={
              pagesFull
                ? `Pages are full (${pagesCount}/${pagesMax}) — remove a page or reset`
                : `Capture the primary display and add it as a page (${addPageShortcut})`
            }
            icon="layers"
            loading={busyAction === "add"}
            disabled={(busyAction !== null && busyAction !== "add") || pagesFull}
            onClick={handleAddPage}
          />
          <FooterButton
            label="Reset"
            title="Clear the pages and the current answer"
            icon="reset"
            loading={busyAction === "reset"}
            disabled={busyAction !== null && busyAction !== "reset"}
            onClick={handleReset}
          />
          <FooterButton
            label="Exit"
            title="Exit Screen Assist and restore the notes overlay"
            icon="x"
            loading={busyAction === "exit"}
            disabled={busyAction !== null && busyAction !== "exit"}
            onClick={handleExit}
          />
        </footer>
      </section>
      <ToastStack variant="overlay" />
    </div>
  );
}
