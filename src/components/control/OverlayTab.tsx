import { useState, type CSSProperties } from "react";
import * as api from "../../api";
import { errorMessage } from "../../lib/tauri";
import { useAppStore } from "../../store";
import type { AppConfig } from "../../types";
import { Icon } from "../Icon";
import { Button, Field, Panel, ToggleRow } from "../ui";

interface OverlayTabProps {
  draft: AppConfig;
  update: (patch: Partial<AppConfig>) => void;
}

const MIN_OPACITY = 40;
const MAX_OPACITY = 100;

function OverlayPreview({ opacity }: { opacity: number }) {
  return (
    <div className="relative mt-3 overflow-hidden rounded-xl border border-white/[0.07] bg-[#1b1740] p-3">
      <div
        className="pointer-events-none absolute inset-0"
        style={{
          background:
            "radial-gradient(circle at 18% 18%, #6366f1 0%, transparent 46%), radial-gradient(circle at 88% 24%, #d946ef 0%, transparent 42%), radial-gradient(circle at 46% 110%, #0ea5e9 0%, transparent 56%)",
        }}
      />
      <div className="pointer-events-none absolute left-3 top-3 w-[40%] space-y-1.5 rounded-lg border border-white/15 bg-white/10 p-2.5">
        <div className="h-1.5 w-1/2 rounded-full bg-white/50" />
        <div className="h-1.5 w-11/12 rounded-full bg-white/25" />
        <div className="h-1.5 w-4/5 rounded-full bg-white/25" />
        <div className="h-1.5 w-2/3 rounded-full bg-white/20" />
        <div className="h-1.5 w-10/12 rounded-full bg-white/20" />
      </div>

      <div
        className="relative ml-auto w-[73%] max-w-[290px] rounded-xl border border-white/10 p-2.5 shadow-[0_20px_45px_-18px_rgba(0,0,0,0.9)]"
        style={{ backgroundColor: `rgba(9, 9, 13, ${opacity})` }}
      >
        <div className="flex items-center gap-1.5">
          <span className="flex h-4 w-4 items-center justify-center rounded bg-gradient-to-br from-indigo-400 to-violet-600 text-white">
            <Icon name="waveform" className="h-2.5 w-2.5" />
          </span>
          <span className="text-[10px] font-semibold text-zinc-100">Echo Notes</span>
          <span className="ml-auto font-mono text-[10px] tabular-nums text-zinc-300">00:12:48</span>
          <Icon name="lock" className="h-3 w-3 text-zinc-400" />
        </div>
        <div className="mt-2 space-y-1.5">
          <div className="h-1.5 w-11/12 rounded-full bg-white/30" />
          <div className="h-1.5 w-full rounded-full bg-white/20" />
          <div className="h-1.5 w-3/5 rounded-full bg-white/15" />
        </div>
        <div className="mt-2.5 rounded-lg border border-white/10 bg-white/[0.06] p-2">
          <div className="flex items-center gap-1">
            <Icon name="sparkles" className="h-2.5 w-2.5 text-indigo-300" />
            <span className="text-[9px] font-semibold uppercase tracking-wider text-indigo-200/80">
              Notes
            </span>
          </div>
          <div className="mt-1.5 space-y-1">
            <div className="h-1.5 w-1/2 rounded-full bg-indigo-200/50" />
            <div className="h-1.5 w-11/12 rounded-full bg-indigo-100/25" />
            <div className="h-1.5 w-4/5 rounded-full bg-indigo-100/20" />
          </div>
        </div>
      </div>

      <div className="relative mt-2.5 flex items-center justify-between text-[10px] text-white/65">
        <span className="rounded-md bg-black/35 px-1.5 py-0.5">Preview over a sample desktop</span>
        <span className="rounded-md bg-black/35 px-1.5 py-0.5 font-mono">{Math.round(opacity * 100)}%</span>
      </div>
    </div>
  );
}

export function OverlayTab({ draft, update }: OverlayTabProps) {
  const pushToast = useAppStore((state) => state.pushToast);
  const [busy, setBusy] = useState<"show" | "hide" | null>(null);

  const opacityPercent = Math.round(
    Math.min(1, Math.max(MIN_OPACITY / 100, draft.overlayOpacity)) * 100,
  );
  const fillPercent = Math.min(
    100,
    Math.max(0, ((opacityPercent - MIN_OPACITY) / (MAX_OPACITY - MIN_OPACITY)) * 100),
  );

  const run = async (kind: "show" | "hide", action: () => Promise<void>) => {
    if (busy) return;
    setBusy(kind);
    try {
      await action();
    } catch (err) {
      pushToast("error", errorMessage(err));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="scroll-slim h-full overflow-y-auto px-5 py-4">
      <div className="space-y-3.5">
        <Panel
          title="Visibility & protection"
          description="Control how the floating overlay behaves while it is on screen."
        >
          <div className="divide-y divide-white/[0.06]">
            <div className="pb-3.5">
              <ToggleRow
                title="Click-through mode"
                description="Clicks pass through the overlay to whatever is underneath. Turn this off to move, resize, or click the overlay; the Lock button on the overlay turns click-through back on without saving."
                checked={draft.overlayClickThrough}
                onChange={(overlayClickThrough) => update({ overlayClickThrough })}
                icon={<Icon name={draft.overlayClickThrough ? "lock" : "unlock"} className="h-3.5 w-3.5" />}
              />
            </div>
            <div className="pt-3.5">
              <ToggleRow
                title="Hide overlay from screen capture"
                description="Asks Windows to leave the overlay out of screen shares and recordings. Uses WDA_EXCLUDEFROMCAPTURE on Windows 10 2004+ and falls back to WDA_MONITOR on older builds."
                checked={draft.captureProtection}
                onChange={(captureProtection) => update({ captureProtection })}
                icon={<Icon name="shield" className="h-3.5 w-3.5" />}
              />
            </div>
          </div>
          <p className="mt-3 text-[11px] leading-relaxed text-zinc-500">
            Click-through and capture protection updates reach the overlay when you save your
            settings.
          </p>
        </Panel>

        <Panel
          title="Appearance"
          description="Tune how solid the overlay panel looks over your desktop."
        >
          <Field
            label="Background opacity"
            htmlFor="overlay-opacity"
            action={
              <span className="rounded-full border border-white/[0.08] bg-white/[0.04] px-2 py-0.5 font-mono text-[11px] text-zinc-300">
                {opacityPercent}%
              </span>
            }
          >
            <div className="flex items-center gap-3">
              <span className="w-8 shrink-0 text-right font-mono text-[10px] text-zinc-600">
                {MIN_OPACITY}%
              </span>
              <input
                id="overlay-opacity"
                type="range"
                min={MIN_OPACITY}
                max={MAX_OPACITY}
                step={1}
                value={opacityPercent}
                onChange={(event) => update({ overlayOpacity: Number(event.target.value) / 100 })}
                className="range flex-1"
                style={{ "--fill": `${fillPercent}%` } as CSSProperties}
                aria-label="Overlay background opacity"
              />
              <span className="w-8 shrink-0 font-mono text-[10px] text-zinc-600">
                {MAX_OPACITY}%
              </span>
            </div>
          </Field>
          <OverlayPreview opacity={opacityPercent / 100} />
          <p className="mt-2 text-[11px] leading-relaxed text-zinc-500">
            Lower values let more of your desktop show through the panel. The preview reflects
            unsaved changes; the real overlay updates after you save.
          </p>
        </Panel>

        <Panel
          title="Overlay window"
          description="Show or hide the floating overlay on demand. It also appears automatically when a recording starts and hides when the recording stops."
        >
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="secondary"
              size="md"
              loading={busy === "show"}
              disabled={busy !== null}
              onClick={() => void run("show", api.showOverlay)}
            >
              {busy !== "show" ? <Icon name="eye" className="h-4 w-4" /> : null}
              Show overlay
            </Button>
            <Button
              variant="ghost"
              size="md"
              className="border border-white/10"
              loading={busy === "hide"}
              disabled={busy !== null}
              onClick={() => void run("hide", api.hideOverlay)}
            >
              {busy !== "hide" ? <Icon name="eyeOff" className="h-4 w-4" /> : null}
              Hide overlay
            </Button>
            <span className="ml-auto text-[11px] text-zinc-500">
              Showing uses your saved settings.
            </span>
          </div>
        </Panel>
      </div>
    </div>
  );
}
