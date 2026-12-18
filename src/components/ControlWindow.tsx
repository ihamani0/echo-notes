import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import * as api from "../api";
import { errorMessage } from "../lib/tauri";
import { useAppStore, type ControlTab } from "../store";
import type { AppConfig } from "../types";
import { AdvancedTab } from "./control/AdvancedTab";
import { AudioTab } from "./control/AudioTab";
import { GeneralTab } from "./control/GeneralTab";
import { OverlayTab } from "./control/OverlayTab";
import { ScreenTab } from "./control/ScreenTab";
import { SessionTab } from "./control/SessionTab";
import { Icon, type IconName } from "./Icon";
import { StatusPill } from "./StatusPill";
import { ToastStack } from "./ToastStack";
import { Button, IconButton, cx } from "./ui";

// The backend hands the startup warning out only once. Cache the request at
// module scope so React StrictMode's double effect in development does not
// consume it on the discarded first mount.
let startupWarningRequest: Promise<string | null> | null = null;

function loadStartupWarning(): Promise<string | null> {
  if (!startupWarningRequest) startupWarningRequest = api.takeStartupWarning();
  return startupWarningRequest;
}

const TABS: { id: ControlTab; label: string; icon: IconName }[] = [
  { id: "session", label: "Session", icon: "mic" },
  { id: "general", label: "General", icon: "settings" },
  { id: "audio", label: "Audio", icon: "volume" },
  { id: "screen", label: "Screen Assist", icon: "monitor" },
  { id: "overlay", label: "Overlay", icon: "layers" },
  { id: "advanced", label: "Advanced", icon: "sliders" },
];

export function ControlWindow() {
  const config = useAppStore((state) => state.config);
  const status = useAppStore((state) => state.status);
  const hydrationError = useAppStore((state) => state.hydrationError);

  const [draft, setDraft] = useState<AppConfig | null>(config);
  const [tab, setTab] = useState<ControlTab>(() =>
    config && !config.deepgramApiKey.trim() ? "general" : "session",
  );
  const [saving, setSaving] = useState(false);
  const [warning, setWarning] = useState<string | null>(null);

  const draftRef = useRef<AppConfig | null>(draft);
  draftRef.current = draft;
  const prevConfigRef = useRef<AppConfig | null>(config);
  const savingRef = useRef(false);

  // Pick up backend config changes (e.g. a save that normalized values) unless
  // the user has edited the draft further since the previous saved config.
  useEffect(() => {
    if (!config) return;
    const previousConfig = prevConfigRef.current;
    prevConfigRef.current = config;
    setDraft((prev) => {
      if (!prev) return config;
      if (JSON.stringify(prev) === JSON.stringify(config)) return prev;
      if (previousConfig && JSON.stringify(prev) === JSON.stringify(previousConfig)) {
        return config;
      }
      return prev;
    });
  }, [config]);

  // Read the one-shot startup warning (e.g. the saved shortcut was already taken).
  useEffect(() => {
    let alive = true;
    loadStartupWarning()
      .then((value) => {
        if (alive && value) setWarning(value);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  const dirty = useMemo(() => {
    if (!config || !draft) return false;
    return JSON.stringify(draft) !== JSON.stringify(config);
  }, [config, draft]);

  const update = useCallback((patch: Partial<AppConfig>) => {
    setDraft((prev) => (prev ? { ...prev, ...patch } : prev));
  }, []);

  const handleSave = useCallback(async () => {
    if (savingRef.current) return;
    const submitted = draftRef.current;
    const savedConfig = useAppStore.getState().config;
    if (!submitted || !savedConfig) return;
    if (JSON.stringify(submitted) === JSON.stringify(savedConfig)) return;

    savingRef.current = true;
    setSaving(true);
    try {
      const saved = await api.saveConfig(submitted);
      const store = useAppStore.getState();
      store.applyConfig(saved);
      if (
        saved.openaiApiKey.trim().length > 0 &&
        saved.openaiApiKey !== savedConfig.openaiApiKey
      ) {
        // A key was added or replaced: clear any stale "add your key" notes error.
        store.clearNotesError();
      }
      if (draftRef.current === submitted) setDraft(saved);
      store.pushToast("success", "Settings saved");
    } catch (err) {
      useAppStore.getState().pushToast("error", errorMessage(err));
    } finally {
      savingRef.current = false;
      setSaving(false);
    }
  }, []);

  const handleDiscard = useCallback(() => {
    const savedConfig = useAppStore.getState().config;
    if (savedConfig) setDraft(savedConfig);
  }, []);

  // Ctrl+S saves when there are unsaved changes. ShortcutRecorder stops
  // propagation while recording, so its combinations never reach this handler.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "s") {
        event.preventDefault();
        if (dirty && !savingRef.current) void handleSave();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [dirty, handleSave]);

  if (!config || !draft) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-3 px-6 text-center">
        <div className="flex h-12 w-12 items-center justify-center rounded-2xl border border-rose-400/20 bg-rose-500/[0.08] text-rose-300">
          <Icon name="alert" className="h-5 w-5" />
        </div>
        <div>
          <h1 className="text-sm font-semibold text-zinc-100">Could not load Echo Notes settings</h1>
          <p className="mx-auto mt-1 max-w-sm text-xs leading-relaxed text-zinc-500">
            {hydrationError ?? "The app could not read its configuration from the backend."}
          </p>
        </div>
        <Button variant="secondary" size="md" onClick={() => window.location.reload()}>
          <Icon name="refresh" className="h-3.5 w-3.5" />
          Try again
        </Button>
        <ToastStack />
      </div>
    );
  }

  const showFooter = dirty || tab !== "session";

  let content: ReactNode;
  switch (tab) {
    case "general":
      content = <GeneralTab draft={draft} update={update} />;
      break;
    case "audio":
      content = <AudioTab draft={draft} update={update} />;
      break;
    case "screen":
      content = <ScreenTab draft={draft} update={update} />;
      break;
    case "overlay":
      content = <OverlayTab draft={draft} update={update} />;
      break;
    case "advanced":
      content = <AdvancedTab draft={draft} update={update} />;
      break;
    default:
      content = <SessionTab config={config} onOpenTab={setTab} />;
      break;
  }

  return (
    <div className="flex h-full min-h-0 flex-col overflow-hidden text-zinc-100">
      <header className="flex shrink-0 items-center justify-between gap-3 px-5 pb-3 pt-4">
        <div className="flex min-w-0 items-center gap-2.5">
          <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[10px] bg-gradient-to-br from-indigo-400 to-violet-600 text-white shadow-[0_8px_24px_-10px_rgba(99,102,241,0.9)]">
            <Icon name="waveform" className="h-[18px] w-[18px]" />
          </span>
          <div className="min-w-0">
            <h1 className="text-[15px] font-semibold leading-tight tracking-tight text-zinc-50">
              Echo Notes
            </h1>
            <p className="truncate text-[11px] leading-tight text-zinc-500">
              Ambient notes for the audio on your PC
            </p>
          </div>
        </div>
        <StatusPill status={status} />
      </header>

      {warning ? (
        <div
          role="alert"
          className="mx-5 mb-3 flex shrink-0 items-start gap-2.5 rounded-xl border border-amber-400/20 bg-amber-400/[0.07] px-3 py-2 text-xs text-amber-100/90"
        >
          <Icon name="alert" className="mt-0.5 h-4 w-4 shrink-0 text-amber-300" />
          <div className="min-w-0 flex-1">
            <p className="font-medium text-amber-100">Shortcut setup issue</p>
            <p className="mt-0.5 break-words leading-relaxed text-amber-100/70">{warning}</p>
            <button
              type="button"
              onClick={() => {
                setWarning(null);
                setTab("general");
              }}
              className="mt-1.5 rounded-lg border border-amber-300/20 bg-amber-300/[0.08] px-2 py-0.5 text-[11px] font-medium text-amber-100 transition hover:bg-amber-300/[0.16] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-amber-300/60"
            >
              Choose another shortcut
            </button>
          </div>
          <IconButton label="Dismiss warning" onClick={() => setWarning(null)}>
            <Icon name="x" className="h-3.5 w-3.5" />
          </IconButton>
        </div>
      ) : null}

      <nav
        aria-label="Sections"
        className="mx-5 mb-1 flex shrink-0 items-center gap-1 rounded-xl border border-white/[0.06] bg-white/[0.025] p-1"
      >
        {TABS.map((item) => {
          const active = tab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              aria-current={active ? "page" : undefined}
              onClick={() => setTab(item.id)}
              className={cx(
                "flex h-8 min-w-0 flex-1 items-center justify-center gap-1 whitespace-nowrap rounded-lg px-1.5 text-[11px] font-medium transition focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70",
                active
                  ? "bg-white/[0.09] text-zinc-50 shadow-[0_1px_0_rgba(255,255,255,0.06)_inset,0_6px_16px_-8px_rgba(0,0,0,0.8)]"
                  : "text-zinc-500 hover:bg-white/[0.04] hover:text-zinc-200",
              )}
            >
              <Icon name={item.icon} className="h-3.5 w-3.5" />
              {item.label}
            </button>
          );
        })}
      </nav>

      <main className="min-h-0 flex-1 overflow-hidden">{content}</main>

      {showFooter ? (
        <footer className="flex shrink-0 items-center justify-between gap-3 border-t border-white/[0.07] bg-ink-900/80 px-5 py-3">
          <div className="flex min-w-0 items-center gap-2 text-xs">
            {dirty ? (
              <>
                <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-amber-400" />
                <span className="truncate text-amber-200/90">You have unsaved changes</span>
              </>
            ) : (
              <>
                <Icon name="check" className="h-3.5 w-3.5 shrink-0 text-emerald-400" />
                <span className="truncate text-zinc-500">All settings saved</span>
              </>
            )}
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <Button variant="ghost" size="sm" disabled={!dirty || saving} onClick={handleDiscard}>
              Discard
            </Button>
            <Button
              variant="primary"
              size="sm"
              loading={saving}
              disabled={!dirty}
              onClick={() => void handleSave()}
            >
              Save changes
            </Button>
          </div>
        </footer>
      ) : null}

      <ToastStack />
    </div>
  );
}
