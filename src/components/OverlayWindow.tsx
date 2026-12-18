import { useEffect, useRef, useState } from "react";
import * as api from "../api";
import { formatElapsed, prettyShortcut, useNow } from "../lib/format";
import { errorMessage } from "../lib/tauri";
import { useAppStore } from "../store";
import { Icon } from "./Icon";
import { LevelMeter } from "./LevelMeter";
import { MarkdownLite } from "./MarkdownLite";
import { ScreenOverlay } from "./ScreenOverlay";
import { isLivePhase } from "./StatusPill";
import { ToastStack } from "./ToastStack";
import { TranscriptList } from "./TranscriptList";
import { Button, Spinner, cx } from "./ui";

const SKELETON_ROWS = ["w-1/3", "w-full", "w-11/12", "w-4/5", "w-2/3", "w-11/12"];

function clampOpacity(value: number): number {
  if (!Number.isFinite(value)) return 0.9;
  return Math.min(1, Math.max(0.4, value));
}

export function OverlayWindow() {
  const config = useAppStore((state) => state.config);
  const status = useAppStore((state) => state.status);
  const session = useAppStore((state) => state.session);
  const partial = useAppStore((state) => state.partial);
  const level = useAppStore((state) => state.level);
  const notesStreaming = useAppStore((state) => state.notesStreaming);
  const notesError = useAppStore((state) => state.notesError);
  const interactive = useAppStore((state) => state.interactive);
  const overlayMode = useAppStore((state) => state.overlayMode);
  const pushToast = useAppStore((state) => state.pushToast);

  const [stopping, setStopping] = useState(false);
  const notesRef = useRef<HTMLDivElement>(null);
  const pinnedRef = useRef(true);

  const phase = status.state;
  const live = isLivePhase(phase);
  const recording = phase === "recording";
  const opacity = clampOpacity(config?.overlayOpacity ?? 0.9);

  const sessionStartedAt = status.startedAt ?? session?.startedAt ?? null;
  const now = useNow(live);
  let elapsed = 0;
  if (live && sessionStartedAt) {
    const started = Date.parse(sessionStartedAt);
    if (Number.isFinite(started)) elapsed = Math.max(0, now - started);
  }
  const timer = formatElapsed(elapsed);

  const transcript = session?.transcript ?? [];
  const notes = session?.notes ?? "";
  const hasNotes = notes.trim().length > 0;
  const hasSession = Boolean(session);
  const showTranscript = live || hasSession;
  const showNotes = notesStreaming || hasNotes || Boolean(notesError);
  const showErrorBanner = phase === "error";

  useEffect(() => {
    pinnedRef.current = true;
    const el = notesRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [session?.id]);

  useEffect(() => {
    const el = notesRef.current;
    if (el && pinnedRef.current) el.scrollTop = el.scrollHeight;
  }, [notes, notesStreaming]);

  if (overlayMode === "screen") {
    return <ScreenOverlay />;
  }

  const handleNotesScroll = () => {
    const el = notesRef.current;
    if (!el) return;
    pinnedRef.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
  };

  const lockOverlay = async () => {
    try {
      await api.setOverlayInteractive(false);
    } catch (err) {
      pushToast("error", errorMessage(err));
    }
  };

  const stopRecording = async () => {
    if (stopping) return;
    setStopping(true);
    try {
      await api.stopRecording();
    } catch (err) {
      pushToast("error", errorMessage(err));
    } finally {
      setStopping(false);
    }
  };

  let statusLabel: string;
  if (phase === "recording") statusLabel = "Recording";
  else if (phase === "starting") statusLabel = "Starting…";
  else if (phase === "stopping") statusLabel = "Finishing…";
  else if (phase === "error") statusLabel = "Needs attention";
  else if (hasNotes && !live) statusLabel = "Notes ready";
  else if (hasSession && !live) statusLabel = "Stopped";
  else statusLabel = "Ready";

  return (
    <div className="h-full w-full p-2.5">
      <section
        aria-label="Echo Notes overlay"
        className={cx(
          "flex h-full w-full flex-col overflow-hidden rounded-2xl border shadow-[0_24px_60px_-20px_rgba(0,0,0,0.85)] backdrop-blur-md transition-colors",
          interactive
            ? "border-indigo-400/55 ring-2 ring-indigo-400/25"
            : "border-white/[0.09]",
        )}
        style={{ backgroundColor: `rgba(10, 10, 14, ${opacity})` }}
      >
        <header
          data-tauri-drag-region
          className="flex shrink-0 items-center gap-2.5 border-b border-white/[0.07] px-3 py-2.5"
        >
          <span
            data-tauri-drag-region
            className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-gradient-to-br from-indigo-400 to-violet-600 text-white shadow-[0_6px_18px_-8px_rgba(99,102,241,0.95)]"
          >
            <Icon name="waveform" className="h-3.5 w-3.5" />
          </span>
          <div data-tauri-drag-region className="flex min-w-0 flex-1 flex-col">
            <span
              data-tauri-drag-region
              className="truncate text-xs font-semibold leading-tight tracking-tight text-zinc-50"
            >
              Echo Notes
            </span>
            <span
              data-tauri-drag-region
              className="flex items-center gap-1.5 truncate text-[10px] leading-tight text-zinc-500"
            >
              {recording ? (
                <span data-tauri-drag-region className="relative flex h-1.5 w-1.5 shrink-0">
                  <span
                    data-tauri-drag-region
                    className="absolute inline-flex h-full w-full animate-ping rounded-full bg-rose-400 opacity-70"
                  />
                  <span
                    data-tauri-drag-region
                    className="relative inline-flex h-1.5 w-1.5 rounded-full bg-rose-400"
                  />
                </span>
              ) : (
                <span
                  data-tauri-drag-region
                  className={cx(
                    "h-1.5 w-1.5 shrink-0 rounded-full",
                    phase === "error"
                      ? "bg-amber-400"
                      : live
                        ? "bg-indigo-400"
                        : "bg-zinc-600",
                  )}
                />
              )}
              <span data-tauri-drag-region className={cx(recording && "text-rose-200/90")}>
                {statusLabel}
              </span>
            </span>
          </div>

          <span
            data-tauri-drag-region
            className={cx(
              "shrink-0 font-mono text-sm font-semibold tabular-nums tracking-tight",
              live ? "text-zinc-50" : "text-zinc-400",
            )}
          >
            {timer}
          </span>

          {interactive ? (
            <>
              {recording ? (
                <Button
                  variant="danger"
                  size="sm"
                  className="h-7 rounded-lg px-2 text-[11px]"
                  loading={stopping}
                  onClick={() => void stopRecording()}
                  title="Stop recording"
                >
                  {!stopping ? <Icon name="stop" className="h-3 w-3" /> : null}
                  Stop
                </Button>
              ) : null}
              <button
                type="button"
                onClick={() => void lockOverlay()}
                title="Lock the overlay (turn click-through back on)"
                aria-label="Lock the overlay and turn click-through back on"
                className="flex h-7 shrink-0 items-center gap-1 rounded-lg border border-indigo-300/30 bg-indigo-400/15 px-2 text-[10px] font-medium text-indigo-100 transition hover:bg-indigo-400/25 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-300/70"
              >
                <Icon name="unlock" className="h-3.5 w-3.5" />
                Lock
              </button>
            </>
          ) : (
            <div
              title="Click-through is on. Toggle it from the tray menu or the Echo Notes control window."
              className="flex h-6 shrink-0 items-center gap-1 rounded-md border border-white/[0.08] bg-white/[0.04] px-1.5 text-[10px] text-zinc-400"
            >
              <Icon name="lock" className="h-3 w-3" />
              <span>Click-through</span>
            </div>
          )}
        </header>

        <div className="flex shrink-0 items-center gap-2.5 px-3 py-2">
          <Icon name="volume" className="h-3.5 w-3.5 shrink-0 text-zinc-500" />
          <LevelMeter level={level} segments={24} className="h-2 flex-1" />
        </div>

        {showErrorBanner && status.message ? (
          <div
            role="alert"
            className="mx-3 mb-2 flex shrink-0 items-start gap-2 rounded-xl border border-rose-400/25 bg-rose-500/[0.10] px-2.5 py-2 text-[11px] leading-relaxed text-rose-100/90"
          >
            <Icon name="alert" className="mt-0.5 h-3.5 w-3.5 shrink-0 text-rose-300" />
            <p className="min-w-0 flex-1 break-words">{status.message}</p>
          </div>
        ) : null}

        <div className="flex min-h-0 flex-1 flex-col">
          {showTranscript ? (
            <section
              className={cx(
                "flex min-h-0 flex-col border-white/[0.06]",
                showNotes ? "max-h-[38%] shrink-0 border-b" : "flex-1",
              )}
            >
              <div className="flex shrink-0 items-center justify-between px-3.5 pb-1 pt-1.5">
                <span className="text-[10px] font-semibold uppercase tracking-[0.14em] text-zinc-500">
                  Transcript
                </span>
                {transcript.length > 0 ? (
                  <span className="font-mono text-[10px] text-zinc-600">
                    {transcript.length} {transcript.length === 1 ? "line" : "lines"}
                  </span>
                ) : null}
              </div>
              <TranscriptList
                compact
                className="min-h-0 flex-1"
                lines={transcript}
                startedAt={sessionStartedAt}
                partial={partial}
                live={phase === "recording" || phase === "starting"}
                resetKey={session?.id ?? null}
                emptyTitle={live ? "Listening…" : "No speech captured"}
                emptyHint={
                  live
                    ? "Captions appear here as people speak in the audio playing on this PC."
                    : "This recording finished without any detected speech."
                }
              />
            </section>
          ) : null}

          {showNotes ? (
            <section className="flex min-h-0 flex-1 flex-col">
              <div className="flex shrink-0 items-center justify-between gap-2 px-3.5 pb-1 pt-2">
                <span className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-[0.14em] text-indigo-200/75">
                  <Icon name="sparkles" className="h-3 w-3" />
                  Notes
                </span>
                {notesStreaming ? (
                  <span className="flex items-center gap-1.5 text-[10px] text-indigo-200/70">
                    <Spinner className="h-2.5 w-2.5" />
                    Writing…
                  </span>
                ) : null}
              </div>

              {notesError ? (
                <div
                  role="alert"
                  className="mx-3 mb-1.5 flex shrink-0 items-start gap-2 rounded-lg border border-rose-400/20 bg-rose-500/[0.08] px-2.5 py-1.5 text-[11px] leading-relaxed text-rose-200/90"
                >
                  <Icon name="alert" className="mt-0.5 h-3.5 w-3.5 shrink-0 text-rose-300" />
                  <p className="min-w-0 flex-1 break-words">{notesError}</p>
                </div>
              ) : null}

              {hasNotes ? (
                <div
                  ref={notesRef}
                  onScroll={handleNotesScroll}
                  className="scroll-slim select-text min-h-0 flex-1 overflow-y-auto px-3.5 pb-3 pt-1"
                >
                  <MarkdownLite compact markdown={notes} streaming={notesStreaming} />
                </div>
              ) : notesStreaming ? (
                <div className="min-h-0 flex-1 space-y-2 overflow-hidden px-3.5 pb-3 pt-1.5" aria-hidden="true">
                  {SKELETON_ROWS.map((width, index) => (
                    <div
                      key={index}
                      className={cx(
                        "animate-shimmer h-2 rounded-full bg-[linear-gradient(90deg,rgba(255,255,255,0.05),rgba(255,255,255,0.12),rgba(255,255,255,0.05))] bg-[length:200%_100%]",
                        width,
                      )}
                    />
                  ))}
                </div>
              ) : (
                <div className="min-h-0 flex-1 px-3.5 pb-3 pt-1 text-[11px] leading-relaxed text-zinc-500">
                  Notes weren&apos;t generated. Open the Echo Notes window to try again.
                </div>
              )}
            </section>
          ) : null}

          {!showTranscript && !showNotes ? (
            <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 px-5 text-center">
              <span className="flex h-10 w-10 items-center justify-center rounded-2xl border border-white/[0.08] bg-white/[0.035] text-indigo-300/80">
                <Icon name="waveform" className="h-4.5 w-4.5" />
              </span>
              <p className="text-xs font-medium text-zinc-300">Ready when you are</p>
              <p className="max-w-[250px] text-[11px] leading-relaxed text-zinc-500">
                Press the global shortcut to start capturing the audio playing on this PC. Live
                captions and notes will show up here.
              </p>
              {config ? (
                <span className="mt-1 inline-flex items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.035] px-2 py-1 font-mono text-[10px] text-zinc-400">
                  <Icon name="keyboard" className="h-3 w-3" />
                  {prettyShortcut(config.globalShortcut)}
                </span>
              ) : null}
            </div>
          ) : null}
        </div>
      </section>
      <ToastStack variant="overlay" />
    </div>
  );
}
