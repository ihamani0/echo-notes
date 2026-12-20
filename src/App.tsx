import { ControlWindow } from "./components/ControlWindow";
import { Icon } from "./components/Icon";
import { OverlayWindow } from "./components/OverlayWindow";
import { ScreenOverlay } from "./components/ScreenOverlay";
import { Spinner } from "./components/ui";
import { useAppEvents } from "./hooks/useAppEvents";
import { useAppStore } from "./store";
import type { WindowLabel } from "./lib/tauri";

function BootSplash({ label }: { label: WindowLabel }) {
  if (label === "overlay") {
    return (
      <div className="flex h-full w-full items-center justify-center p-2">
        <div className="flex h-full w-full items-center justify-center rounded-2xl border border-white/10 bg-[rgba(9,9,13,0.92)] shadow-card">
          <div className="flex items-center gap-2 text-xs text-zinc-400">
            <Spinner className="h-3.5 w-3.5 text-indigo-300" />
            Loading Echo Notes…
          </div>
        </div>
      </div>
    );
  }

  if (label === "screen-overlay") {
    return (
      <div className="flex h-full w-full items-stretch p-1.5">
        <div className="flex h-full w-full items-center justify-center rounded-2xl border border-white/10 bg-[rgba(9,9,13,0.92)] shadow-card">
          <div className="flex items-center gap-2 text-[11px] text-zinc-400">
            <Spinner className="h-3 w-3 text-indigo-300" />
            Loading Screen Assist…
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full w-full flex-col items-center justify-center gap-4">
      <span className="flex h-12 w-12 items-center justify-center rounded-2xl bg-gradient-to-br from-indigo-400 to-violet-600 text-white shadow-[0_16px_40px_-14px_rgba(99,102,241,0.9)]">
        <Icon name="waveform" className="h-6 w-6" />
      </span>
      <div className="flex items-center gap-2 text-xs text-zinc-500">
        <Spinner className="h-3.5 w-3.5 text-indigo-300" />
        Loading Echo Notes…
      </div>
    </div>
  );
}

export default function App({ label }: { label: WindowLabel }) {
  useAppEvents();
  const hydrated = useAppStore((state) => state.hydrated);

  if (!hydrated) return <BootSplash label={label} />;
  if (label === "screen-overlay") return <ScreenOverlay />;
  return label === "overlay" ? <OverlayWindow /> : <ControlWindow />;
}
