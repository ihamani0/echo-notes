import { cx } from "./ui";

interface LevelMeterProps {
  /** Raw level from the backend, 0..1. */
  level: number;
  segments?: number;
  className?: string;
}

/**
 * Segmented system-audio meter. The backend emits RMS * 5, so a square-root
 * curve keeps quiet speech visible without pinning loud audio.
 */
export function LevelMeter({ level, segments = 28, className }: LevelMeterProps) {
  const raw = Number.isFinite(level) ? Math.min(1, Math.max(0, level)) : 0;
  const scaled = raw <= 0 ? 0 : Math.min(1, Math.sqrt(raw) * 1.05);
  const active = Math.round(scaled * segments);

  return (
    <div
      role="meter"
      aria-label="System audio level"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(scaled * 100)}
      className={cx("flex h-2.5 w-full items-center gap-[3px]", className)}
    >
      {Array.from({ length: segments }, (_, index) => {
        const position = (index + 1) / segments;
        const isActive = index < active;
        const color =
          position > 0.88 ? "bg-rose-400" : position > 0.7 ? "bg-violet-300" : "bg-indigo-400";
        return (
          <span
            key={index}
            style={{ transform: isActive ? "scaleY(1)" : "scaleY(0.55)" }}
            className={cx(
              "h-full min-w-0 flex-1 rounded-full transition-all duration-100 ease-out",
              isActive ? color : "bg-white/[0.07]",
            )}
          />
        );
      })}
    </div>
  );
}
