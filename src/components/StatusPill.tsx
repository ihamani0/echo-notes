import type { SessionPhase, SessionStatus } from "../types";
import { Icon } from "./Icon";
import { cx, Spinner } from "./ui";

export const PHASE_LABEL: Record<SessionPhase, string> = {
  idle: "Idle",
  starting: "Starting",
  recording: "Recording",
  stopping: "Finishing",
  error: "Error",
};

export const PHASE_LONG_LABEL: Record<SessionPhase, string> = {
  idle: "Ready to record",
  starting: "Starting up",
  recording: "Recording",
  stopping: "Finishing recording",
  error: "Needs attention",
};

export function isLivePhase(phase: SessionPhase): boolean {
  return phase === "starting" || phase === "recording" || phase === "stopping";
}

export function StatusPill({ status, className }: { status: SessionStatus; className?: string }) {
  const phase = status.state;
  const message = status.message?.trim() || null;
  const tone =
    phase === "recording" || phase === "error"
      ? "border-rose-400/25 bg-rose-500/[0.08] text-rose-100"
      : phase === "starting" || phase === "stopping"
        ? "border-indigo-400/25 bg-indigo-500/[0.10] text-indigo-100"
        : "border-white/10 bg-white/[0.04] text-zinc-300";

  const label = phase === "error" ? (message ?? PHASE_LONG_LABEL.error) : PHASE_LONG_LABEL[phase];

  return (
    <div
      title={message ?? label}
      role="status"
      className={cx(
        "flex h-7 min-w-0 max-w-[300px] shrink items-center gap-2 rounded-full border px-3 text-xs font-medium",
        tone,
        className,
      )}
    >
      {phase === "recording" ? (
        <span className="relative flex h-2 w-2 shrink-0">
          <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-rose-400 opacity-60" />
          <span className="relative inline-flex h-2 w-2 rounded-full bg-rose-400" />
        </span>
      ) : phase === "starting" || phase === "stopping" ? (
        <Spinner className="h-3 w-3 shrink-0" />
      ) : phase === "error" ? (
        <Icon name="alert" className="h-3.5 w-3.5 shrink-0 text-rose-300" />
      ) : (
        <span className="h-2 w-2 shrink-0 rounded-full bg-zinc-500" />
      )}
      <span className="truncate">{label}</span>
      {phase === "recording" && message ? (
        <span className="max-w-[150px] truncate font-normal text-rose-100/70">· {message}</span>
      ) : null}
    </div>
  );
}
