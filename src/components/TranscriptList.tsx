import { useEffect, useRef } from "react";
import { relativeTime } from "../lib/format";
import type { TranscriptLine } from "../types";
import { Icon } from "./Icon";
import { cx } from "./ui";

interface TranscriptListProps {
  lines: TranscriptLine[];
  startedAt: string | null | undefined;
  partial: string;
  /** True while a recording is live, so the empty state shows a listening hint. */
  live?: boolean;
  compact?: boolean;
  /** Changing this value (the session id) re-pins auto-scroll to the bottom. */
  resetKey?: string | null;
  className?: string;
  emptyTitle?: string;
  emptyHint?: string;
}

export function TranscriptList({
  lines,
  startedAt,
  partial,
  live = false,
  compact = false,
  resetKey,
  className,
  emptyTitle = "No transcript yet",
  emptyHint,
}: TranscriptListProps) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const pinnedRef = useRef(true);

  useEffect(() => {
    pinnedRef.current = true;
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [resetKey]);

  useEffect(() => {
    const el = scrollRef.current;
    if (el && pinnedRef.current) el.scrollTop = el.scrollHeight;
  }, [lines, partial]);

  if (lines.length === 0 && !partial) {
    return (
      <div
        className={cx(
          "flex h-full min-h-0 flex-col items-center justify-center gap-2 px-5 py-4 text-center",
          className,
        )}
      >
        <span className="flex h-9 w-9 items-center justify-center rounded-xl border border-white/[0.07] bg-white/[0.03] text-zinc-500">
          <Icon name="waveform" className="h-4 w-4" />
        </span>
        <p className="text-xs font-medium text-zinc-300">{emptyTitle}</p>
        {emptyHint ? (
          <p className="max-w-[230px] text-[11px] leading-relaxed text-zinc-500">{emptyHint}</p>
        ) : null}
        {live ? (
          <span className="mt-0.5 inline-flex items-center gap-1.5 text-[10px] font-medium uppercase tracking-wider text-indigo-200/70">
            <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-indigo-300" />
            Listening for speech
          </span>
        ) : null}
      </div>
    );
  }

  const handleScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    pinnedRef.current = el.scrollHeight - el.scrollTop - el.clientHeight < 56;
  };

  return (
    <div
      ref={scrollRef}
      onScroll={handleScroll}
      className={cx("scroll-slim min-h-0 overflow-y-auto px-2 py-2", className)}
    >
      <div className="flex flex-col gap-0.5">
        {lines.map((line, index) => (
          <div
            key={`${line.timestamp}-${index}`}
            className="flex gap-2.5 rounded-lg px-1.5 py-1.5 transition-colors hover:bg-white/[0.03]"
          >
            <span
              className={cx(
                "mt-[3px] shrink-0 text-right font-mono text-[10px] tabular-nums text-zinc-600",
                compact ? "w-8" : "w-9",
              )}
            >
              {relativeTime(line.timestamp, startedAt) || "--:--"}
            </span>
            <p
              className={cx(
                "select-text min-w-0 flex-1 break-words leading-relaxed text-zinc-200",
                compact ? "text-xs" : "text-[13px]",
              )}
            >
              {line.text}
            </p>
          </div>
        ))}
        {partial ? (
          <div className="flex gap-2.5 rounded-lg px-1.5 py-1.5">
            <span className={cx("mt-[5px] flex shrink-0 justify-end", compact ? "w-8" : "w-9")}>
              <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-indigo-400" />
            </span>
            <p
              className={cx(
                "select-text min-w-0 flex-1 break-words italic leading-relaxed text-indigo-100/75",
                compact ? "text-xs" : "text-[13px]",
              )}
            >
              {partial}
              <span className="ml-1 inline-block h-3 w-[2px] translate-y-0.5 rounded-full bg-indigo-300/80" />
            </p>
          </div>
        ) : null}
      </div>
    </div>
  );
}
