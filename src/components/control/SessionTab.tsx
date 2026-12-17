import { useEffect, useRef, useState } from "react";
import * as api from "../../api";
import { copyToClipboard } from "../../lib/clipboard";
import { formatElapsed, useNow } from "../../lib/format";
import { errorMessage } from "../../lib/tauri";
import { useAppStore, type ControlTab } from "../../store";
import type { AppConfig } from "../../types";
import { Icon } from "../Icon";
import { LevelMeter } from "../LevelMeter";
import { MarkdownLite } from "../MarkdownLite";
import { isLivePhase } from "../StatusPill";
import { TranscriptList } from "../TranscriptList";
import { Button, IconButton, cx } from "../ui";

interface SessionTabProps {
  config: AppConfig;
  onOpenTab: (tab: ControlTab) => void;
}

const SKELETON_ROWS = [
  "h-3 w-1/3",
  "h-2.5 w-full",
  "h-2.5 w-11/12",
  "h-2.5 w-4/5",
  "h-2.5 w-2/3",
  "h-2.5 w-11/12",
  "h-2.5 w-3/4",
];

function NotesSkeleton() {
  return (
    <div className="space-y-2.5" aria-hidden="true">
      {SKELETON_ROWS.map((width, index) => (
        <div
          key={index}
          className={cx(
            "animate-shimmer rounded-full bg-[linear-gradient(90deg,rgba(255,255,255,0.045),rgba(255,255,255,0.11),rgba(255,255,255,0.045))] bg-[length:200%_100%]",
            width,
          )}
        />
      ))}
    </div>
  );
}

export function SessionTab({ config, onOpenTab }: SessionTabProps) {
  const status = useAppStore((state) => state.status);
  const session = useAppStore((state) => state.session);
  const partial = useAppStore((state) => state.partial);
  const notesStreaming = useAppStore((state) => state.notesStreaming);
  const notesError = useAppStore((state) => state.notesError);
  const exportedPath = useAppStore((state) => state.exportedPath);
  const lastStopped = useAppStore((state) => state.lastStopped);
  const level = useAppStore((state) => state.level);
  const pushToast = useAppStore((state) => state.pushToast);

  const [action, setAction] = useState<"start" | "stop" | null>(null);
  const [notesBusy, setNotesBusy] = useState(false);
  const [exporting, setExporting] = useState(false);

  const notesScrollRef = useRef<HTMLDivElement>(null);
  const notesPinnedRef = useRef(true);
  const wasStreamingRef = useRef(false);

  const phase = status.state;
  const live = isLivePhase(phase);
  const hasDeepgramKey = config.deepgramApiKey.trim().length > 0;
  const hasOpenAiKey = config.openaiApiKey.trim().length > 0;
  const transcript = session?.transcript ?? [];
  const transcriptCount = transcript.length;
  const hasTranscript = transcriptCount > 0;
  const notesText = session?.notes ?? "";
  const hasNotes = notesText.trim().length > 0;
  const sessionStartedAt = status.startedAt ?? session?.startedAt ?? null;

  const now = useNow(live);
  let elapsed = 0;
  if (live && sessionStartedAt) {
    const started = Date.parse(sessionStartedAt);
    if (Number.isFinite(started)) elapsed = Math.max(0, now - started);
  }
  const timer = formatElapsed(elapsed);

  const canGenerate = hasTranscript && hasOpenAiKey && !live;
  const generateDisabled = !canGenerate || notesStreaming || notesBusy;
  const canExport =
    Boolean(session) && !live && (hasTranscript || hasNotes) && !exporting && !notesBusy;

  const generateTitle = live
    ? "Stop the recording before generating notes."
    : !hasTranscript
      ? "There is no transcript to summarize yet."
      : !hasOpenAiKey
        ? "Add your OpenAI API key in General to generate notes."
        : notesStreaming
          ? "Notes are being generated…"
          : hasNotes
            ? "Regenerate notes from this transcript"
            : "Turn this transcript into notes with OpenAI";

  useEffect(() => {
    if (notesStreaming && !wasStreamingRef.current) notesPinnedRef.current = true;
    wasStreamingRef.current = notesStreaming;
    const el = notesScrollRef.current;
    if (el && notesPinnedRef.current) el.scrollTop = el.scrollHeight;
  }, [notesText, notesStreaming]);

  const handleNotesScroll = () => {
    const el = notesScrollRef.current;
    if (!el) return;
    notesPinnedRef.current = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
  };

  const handleStart = async () => {
    if (action) return;
    setAction("start");
    try {
      await api.startRecording();
    } catch (err) {
      pushToast("error", errorMessage(err));
    } finally {
      setAction(null);
    }
  };

  const handleStop = async () => {
    if (action) return;
    setAction("stop");
    try {
      await api.stopRecording();
    } catch (err) {
      pushToast("error", errorMessage(err));
    } finally {
      setAction(null);
    }
  };

  const handleGenerate = async () => {
    if (generateDisabled) return;
    setNotesBusy(true);
    try {
      await api.generateNotes();
    } catch (err) {
      pushToast("error", errorMessage(err));
    } finally {
      setNotesBusy(false);
    }
  };

  const handleExport = async () => {
    if (!canExport) return;
    setExporting(true);
    try {
      const path = await api.exportCurrentSession();
      useAppStore.getState().applyExported(path);
      pushToast("success", "Markdown export saved");
    } catch (err) {
      pushToast("error", errorMessage(err));
    } finally {
      setExporting(false);
    }
  };

  const copyPath = async (path: string, label: string) => {
    try {
      await copyToClipboard(path);
      pushToast("success", `${label} copied`);
    } catch (err) {
      pushToast("error", errorMessage(err));
    }
  };

  const openFolder = async (loader: () => Promise<void>, label: string) => {
    try {
      await loader();
    } catch (err) {
      pushToast("error", `${label}: ${errorMessage(err)}`);
    }
  };

  let recordButton;
  if (phase === "recording" && action !== "stop") {
    recordButton = (
      <Button
        variant="danger"
        size="lg"
        className="min-w-[152px]"
        onClick={() => void handleStop()}
      >
        <Icon name="stop" className="h-3.5 w-3.5" />
        Stop recording
      </Button>
    );
  } else if (phase === "stopping" || action === "stop") {
    recordButton = (
      <Button variant="danger" size="lg" className="min-w-[152px]" loading disabled>
        Finishing…
      </Button>
    );
  } else if (phase === "starting" || phase === "recording" || action === "start") {
    recordButton = (
      <Button variant="primary" size="lg" className="min-w-[152px]" loading disabled>
        Starting…
      </Button>
    );
  } else {
    recordButton = (
      <Button
        variant="primary"
        size="lg"
        className="min-w-[152px]"
        onClick={() => void handleStart()}
      >
        <Icon name="mic" className="h-4 w-4" />
        Start recording
      </Button>
    );
  }

  const sessionPath = lastStopped?.path ?? null;
  const exportPath = exportedPath ?? lastStopped?.exportedPath ?? null;
  const showFiles = Boolean(sessionPath || exportPath);

  return (
    <div className="flex h-full min-h-0 flex-col gap-3 px-5 pb-4 pt-3">
      <section className="relative shrink-0 overflow-hidden rounded-2xl border border-white/[0.07] bg-gradient-to-br from-indigo-500/[0.10] via-white/[0.03] to-white/[0.01] p-4 shadow-card">
        <div className="pointer-events-none absolute -right-16 -top-24 h-52 w-52 rounded-full bg-indigo-500/20 blur-3xl" />
        <div className="relative flex items-start justify-between gap-4">
          <div className="min-w-0">
            <div className="flex items-center gap-2 text-[10px] font-semibold uppercase tracking-[0.16em]">
              {phase === "recording" ? (
                <>
                  <span className="relative flex h-2 w-2">
                    <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-rose-400 opacity-70" />
                    <span className="relative inline-flex h-2 w-2 rounded-full bg-rose-400" />
                  </span>
                  <span className="text-rose-200/90">Recording system audio</span>
                </>
              ) : (
                <>
                  <span
                    className={cx(
                      "h-1.5 w-1.5 rounded-full",
                      phase === "idle" ? "bg-indigo-300/70" : "bg-amber-300/80",
                    )}
                  />
                  <span className="text-indigo-200/70">
                    {phase === "idle"
                      ? "Ready to record"
                      : phase === "starting"
                        ? "Starting recording"
                        : phase === "stopping"
                          ? "Finishing recording"
                          : "Recording stopped"}
                  </span>
                </>
              )}
            </div>
            <div className="mt-1.5 flex flex-wrap items-baseline gap-x-3 gap-y-1">
              <span
                className={cx(
                  "font-mono text-[34px] font-semibold leading-none tracking-tight tabular-nums",
                  live ? "text-zinc-50" : "text-zinc-300/80",
                )}
              >
                {timer}
              </span>
              {live && status.message ? (
                <span className="max-w-[220px] truncate text-xs text-amber-200/80" title={status.message}>
                  {status.message}
                </span>
              ) : null}
            </div>
            <p className="mt-2 max-w-[360px] text-xs leading-relaxed text-zinc-400">
              {live
                ? "Capturing the sound playing on this PC and turning speech into live captions."
                : "Captures the audio your PC plays — calls, videos, streams — not your microphone."}
            </p>
          </div>
          <div className="flex shrink-0 flex-col items-end gap-2">{recordButton}</div>
        </div>

        <div className="relative mt-3.5 flex items-center gap-3">
          <span className="flex shrink-0 items-center gap-1.5 text-[11px] font-medium text-zinc-500">
            <Icon name="volume" className="h-3.5 w-3.5" />
            System audio
          </span>
          <LevelMeter level={level} className="flex-1" />
        </div>

        {!hasDeepgramKey && !live ? (
          <div className="relative mt-3 flex items-center justify-between gap-3 rounded-xl border border-indigo-400/20 bg-indigo-500/[0.08] px-3 py-2 text-xs text-indigo-100/85">
            <span className="min-w-0">Add your Deepgram API key to start transcribing.</span>
            <button
              type="button"
              onClick={() => onOpenTab("general")}
              className="shrink-0 rounded-lg border border-indigo-300/25 bg-indigo-400/10 px-2.5 py-1 text-[11px] font-medium text-indigo-100 transition hover:bg-indigo-400/20 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-300/60"
            >
              Open General
            </button>
          </div>
        ) : null}
      </section>

      <div className="grid min-h-0 flex-1 grid-cols-2 gap-3">
        <section className="flex min-h-0 min-w-0 flex-col rounded-2xl border border-white/[0.07] bg-white/[0.025] shadow-card">
          <header className="flex shrink-0 items-center justify-between gap-2 border-b border-white/[0.06] px-3.5 py-2.5">
            <div className="flex items-center gap-2">
              <h2 className="text-[13px] font-semibold tracking-tight text-zinc-100">Transcript</h2>
              {transcriptCount > 0 ? (
                <span className="rounded-full border border-white/[0.08] bg-white/[0.04] px-1.5 py-px font-mono text-[10px] text-zinc-400">
                  {transcriptCount}
                </span>
              ) : null}
            </div>
            {live ? (
              <span className="flex items-center gap-1.5 text-[10px] font-medium uppercase tracking-wider text-rose-200/70">
                <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-rose-400" />
                Live
              </span>
            ) : null}
          </header>
          <TranscriptList
            className="min-h-0 flex-1"
            lines={transcript}
            startedAt={sessionStartedAt}
            partial={partial}
            live={phase === "recording" || phase === "starting"}
            resetKey={session?.id ?? null}
            emptyTitle="No transcript yet"
            emptyHint={
              live
                ? "Captions will appear here as people speak."
                : "Start a recording to capture live captions from system audio."
            }
          />
        </section>

        <section className="flex min-h-0 min-w-0 flex-col rounded-2xl border border-white/[0.07] bg-white/[0.025] shadow-card">
          <header className="flex shrink-0 flex-wrap items-center justify-between gap-1.5 border-b border-white/[0.06] px-3.5 py-2">
            <div className="flex items-center gap-1.5">
              <Icon name="sparkles" className="h-3.5 w-3.5 text-indigo-300" />
              <h2 className="text-[13px] font-semibold tracking-tight text-zinc-100">Notes</h2>
            </div>
            <div className="flex items-center gap-1.5">
              <Button
                variant={hasNotes ? "secondary" : "primary"}
                size="sm"
                className="h-7 rounded-lg px-2 text-[11px]"
                loading={notesStreaming || notesBusy}
                disabled={generateDisabled}
                onClick={() => void handleGenerate()}
                title={generateTitle}
              >
                {!notesStreaming && !notesBusy ? (
                  <Icon name="sparkles" className="h-3.5 w-3.5" />
                ) : null}
                {notesStreaming ? "Writing…" : hasNotes ? "Regenerate" : "Generate"}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                className="h-7 rounded-lg px-2 text-[11px]"
                loading={exporting}
                disabled={!canExport}
                onClick={() => void handleExport()}
                title="Export this session as a Markdown file"
              >
                {!exporting ? <Icon name="download" className="h-3.5 w-3.5" /> : null}
                Export .md
              </Button>
            </div>
          </header>

          <div className="flex min-h-0 flex-1 flex-col">
            {notesError ? (
              <div
                role="alert"
                className="flex shrink-0 items-start gap-2 border-b border-rose-400/15 bg-rose-500/[0.07] px-3.5 py-2 text-[11px] leading-relaxed text-rose-200/90"
              >
                <Icon name="alert" className="mt-0.5 h-3.5 w-3.5 shrink-0 text-rose-300" />
                <p className="min-w-0 flex-1 break-words">{notesError}</p>
              </div>
            ) : null}

            {hasNotes ? (
              <div
                ref={notesScrollRef}
                onScroll={handleNotesScroll}
                className="scroll-slim select-text min-h-0 flex-1 overflow-y-auto px-3.5 py-3"
              >
                <MarkdownLite markdown={notesText} streaming={notesStreaming} />
              </div>
            ) : notesStreaming ? (
              <div className="min-h-0 flex-1 overflow-hidden px-3.5 py-3" role="status" aria-label="Generating notes">
                <NotesSkeleton />
              </div>
            ) : notesError ? (
              <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-1.5 px-5 py-3 text-center">
                <p className="text-xs font-medium text-rose-200/90">Notes weren't generated</p>
                <p className="max-w-[220px] text-[11px] leading-relaxed text-zinc-500">
                  Check the message above, then try again.
                </p>
              </div>
            ) : (
              <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 px-5 py-3 text-center">
                <span className="flex h-9 w-9 items-center justify-center rounded-xl border border-white/[0.07] bg-white/[0.03] text-indigo-300/80">
                  <Icon name="sparkles" className="h-4 w-4" />
                </span>
                {live ? (
                  <>
                    <p className="text-xs font-medium text-zinc-300">Notes come after recording</p>
                    <p className="max-w-[230px] text-[11px] leading-relaxed text-zinc-500">
                      {hasOpenAiKey
                        ? "Stop the recording to turn the transcript into structured notes automatically."
                        : "Stop the recording, add an OpenAI API key in General, then generate notes from the transcript."}
                    </p>
                  </>
                ) : !hasTranscript ? (
                  <>
                    <p className="text-xs font-medium text-zinc-300">No notes yet</p>
                    <p className="max-w-[230px] text-[11px] leading-relaxed text-zinc-500">
                      Once you have a transcript, generate a summary, key points, and action items with OpenAI.
                    </p>
                  </>
                ) : !hasOpenAiKey ? (
                  <>
                    <p className="text-xs font-medium text-zinc-300">OpenAI key needed</p>
                    <p className="max-w-[230px] text-[11px] leading-relaxed text-zinc-500">
                      Add an OpenAI API key in General to generate notes from this transcript.
                    </p>
                    <button
                      type="button"
                      onClick={() => onOpenTab("general")}
                      className="rounded-lg border border-indigo-300/25 bg-indigo-400/10 px-2.5 py-1 text-[11px] font-medium text-indigo-100 transition hover:bg-indigo-400/20 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-300/60"
                    >
                      Open General
                    </button>
                  </>
                ) : (
                  <>
                    <p className="text-xs font-medium text-zinc-300">Ready for notes</p>
                    <p className="max-w-[230px] text-[11px] leading-relaxed text-zinc-500">
                      Generate a summary, key points, and action items from this transcript.
                    </p>
                  </>
                )}
              </div>
            )}
          </div>
        </section>
      </div>

      {showFiles ? (
        <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-1.5 rounded-xl border border-white/[0.06] bg-white/[0.02] px-3 py-2 text-[11px] text-zinc-500">
          {sessionPath ? (
            <div className="flex min-w-0 flex-1 basis-[240px] items-center gap-1.5">
              <Icon name="folder" className="h-3.5 w-3.5 shrink-0 text-zinc-500" />
              <span className="shrink-0 text-zinc-400">Session</span>
              <span className="select-text min-w-0 flex-1 truncate font-mono text-[10.5px] text-zinc-400" title={sessionPath}>
                {sessionPath}
              </span>
              <IconButton
                label="Copy session file path"
                onClick={() => void copyPath(sessionPath, "Session file path")}
              >
                <Icon name="copy" className="h-3.5 w-3.5" />
              </IconButton>
              <button
                type="button"
                onClick={() => void openFolder(api.openSessionsFolder, "Could not open the sessions folder")}
                className="shrink-0 rounded px-1.5 py-0.5 text-[10.5px] font-medium text-indigo-300 transition hover:bg-indigo-400/10 hover:text-indigo-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70"
              >
                Open folder
              </button>
            </div>
          ) : null}
          {exportPath ? (
            <div className="flex min-w-0 flex-1 basis-[240px] items-center gap-1.5">
              <Icon name="download" className="h-3.5 w-3.5 shrink-0 text-zinc-500" />
              <span className="shrink-0 text-zinc-400">Export</span>
              <span className="select-text min-w-0 flex-1 truncate font-mono text-[10.5px] text-zinc-400" title={exportPath}>
                {exportPath}
              </span>
              <IconButton
                label="Copy export path"
                onClick={() => void copyPath(exportPath, "Export path")}
              >
                <Icon name="copy" className="h-3.5 w-3.5" />
              </IconButton>
              <button
                type="button"
                onClick={() => void openFolder(api.openExportsFolder, "Could not open the exports folder")}
                className="shrink-0 rounded px-1.5 py-0.5 text-[10.5px] font-medium text-indigo-300 transition hover:bg-indigo-400/10 hover:text-indigo-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70"
              >
                Open folder
              </button>
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
