import { useCallback, useEffect, useState } from "react";
import * as api from "../../api";
import { copyToClipboard } from "../../lib/clipboard";
import { errorMessage } from "../../lib/tauri";
import { useAppStore } from "../../store";
import { DEFAULT_NOTES_PROMPT, type AppConfig, type AppInfo } from "../../types";
import { Icon } from "../Icon";
import { Button, IconButton, Panel, Textarea, ToggleRow } from "../ui";

interface AdvancedTabProps {
  draft: AppConfig;
  update: (patch: Partial<AppConfig>) => void;
}

function PathRow({
  label,
  value,
  onOpen,
  onCopy,
  loading,
}: {
  label: string;
  value: string;
  onOpen?: () => void;
  onCopy: () => void;
  loading?: boolean;
}) {
  return (
    <div className="flex items-center gap-2 rounded-xl border border-white/[0.06] bg-ink-950/50 px-3 py-2">
      <div className="min-w-0 flex-1">
        <p className="text-[10px] font-medium uppercase tracking-wider text-zinc-500">{label}</p>
        <p
          className="select-text mt-0.5 truncate font-mono text-[11px] text-zinc-300"
          title={value}
        >
          {loading ? "Loading…" : value || "Unavailable"}
        </p>
      </div>
      <IconButton label={`Copy ${label.toLowerCase()} path`} onClick={onCopy} disabled={!value || loading}>
        <Icon name="copy" className="h-3.5 w-3.5" />
      </IconButton>
      {onOpen ? (
        <button
          type="button"
          disabled={loading}
          onClick={onOpen}
          className="flex h-7 shrink-0 items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.03] px-2 text-[11px] font-medium text-zinc-300 transition hover:bg-white/[0.07] hover:text-zinc-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70 disabled:cursor-not-allowed disabled:opacity-40"
        >
          <Icon name="folder" className="h-3.5 w-3.5" />
          Open
        </button>
      ) : null}
    </div>
  );
}

export function AdvancedTab({ draft, update }: AdvancedTabProps) {
  const pushToast = useAppStore((state) => state.pushToast);
  const status = useAppStore((state) => state.status);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [infoError, setInfoError] = useState<string | null>(null);
  const [confirmQuit, setConfirmQuit] = useState(false);
  const [quitting, setQuitting] = useState(false);

  useEffect(() => {
    let alive = true;
    api
      .getAppInfo()
      .then((value) => {
        if (alive) setInfo(value);
      })
      .catch((err) => {
        if (alive) setInfoError(errorMessage(err));
      });
    return () => {
      alive = false;
    };
  }, []);

  const copy = useCallback(
    async (value: string, label: string) => {
      if (!value) return;
      try {
        await copyToClipboard(value);
        pushToast("success", `${label} copied`);
      } catch (err) {
        pushToast("error", errorMessage(err));
      }
    },
    [pushToast],
  );

  const openFolder = useCallback(
    async (loader: () => Promise<void>, label: string) => {
      try {
        await loader();
      } catch (err) {
        pushToast("error", `${label}: ${errorMessage(err)}`);
      }
    },
    [pushToast],
  );

  const handleQuit = async () => {
    if (quitting) return;
    setQuitting(true);
    try {
      await api.quitApp();
    } catch (err) {
      setQuitting(false);
      setConfirmQuit(false);
      pushToast("error", errorMessage(err));
    }
  };

  const promptIsDefault =
    draft.notesPrompt.trim().length === 0 || draft.notesPrompt === DEFAULT_NOTES_PROMPT;

  return (
    <div className="scroll-slim h-full overflow-y-auto px-5 py-4">
      <div className="space-y-3.5">
        <Panel
          title="Notes prompt"
          description="The system instruction sent to OpenAI together with each transcript."
          action={
            !promptIsDefault ? (
              <Button
                variant="ghost"
                size="sm"
                className="h-7 rounded-lg px-2 text-[11px]"
                onClick={() => update({ notesPrompt: DEFAULT_NOTES_PROMPT })}
                title="Restore the built-in notes prompt"
              >
                <Icon name="reset" className="h-3.5 w-3.5" />
                Reset default
              </Button>
            ) : null
          }
        >
          <Textarea
            id="notes-prompt"
            name="notes-prompt"
            aria-label="Notes prompt"
            rows={7}
            value={draft.notesPrompt}
            placeholder={DEFAULT_NOTES_PROMPT}
            onChange={(event) => update({ notesPrompt: event.target.value })}
            className="scroll-slim min-h-[132px] text-xs leading-relaxed"
            spellCheck
          />
          <p className="mt-2 text-[11px] leading-relaxed text-zinc-500">
            Leaving this blank restores the default prompt when you save. Changes apply to the next
            generation.
          </p>
        </Panel>

        <Panel
          title="Saving & exports"
          description="Decide what Echo Notes writes to disk after each recording."
        >
          <ToggleRow
            title="Auto-export Markdown"
            description="Write a Markdown copy to the exports folder when a recording stops, then refresh it with notes once notes finish generating. You can still export any session manually from the Session tab."
            checked={draft.autoExport}
            onChange={(autoExport) => update({ autoExport })}
            icon={<Icon name="download" className="h-3.5 w-3.5" />}
          />
        </Panel>

        <Panel
          title="Storage"
          description="Echo Notes keeps everything on this computer. API keys live only in the config file below."
        >
          <div className="space-y-2">
            <PathRow
              label="Sessions folder (JSONL transcripts)"
              value={info?.sessionsDir ?? ""}
              loading={!info && !infoError}
              onCopy={() => void copy(info?.sessionsDir ?? "", "Sessions folder path")}
              onOpen={() =>
                void openFolder(api.openSessionsFolder, "Could not open the sessions folder")
              }
            />
            <PathRow
              label="Exports folder (Markdown)"
              value={info?.exportsDir ?? ""}
              loading={!info && !infoError}
              onCopy={() => void copy(info?.exportsDir ?? "", "Exports folder path")}
              onOpen={() =>
                void openFolder(api.openExportsFolder, "Could not open the exports folder")
              }
            />
            <PathRow
              label="Config file"
              value={info?.configPath ?? ""}
              loading={!info && !infoError}
              onCopy={() => void copy(info?.configPath ?? "", "Config file path")}
            />
          </div>
          {infoError ? (
            <p role="alert" className="mt-2.5 text-[11px] leading-relaxed text-rose-300">
              Could not read the storage locations: {infoError}
            </p>
          ) : null}
        </Panel>

        <Panel title="About & quit">
          <div className="flex items-start justify-between gap-4">
            <div className="flex min-w-0 items-center gap-2.5">
              <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-indigo-400 to-violet-600 text-white shadow-[0_8px_24px_-10px_rgba(99,102,241,0.9)]">
                <Icon name="waveform" className="h-4 w-4" />
              </span>
              <div className="min-w-0">
                <p className="text-[13px] font-semibold text-zinc-100">
                  Echo Notes{" "}
                  <span className="font-mono text-[11px] font-normal text-zinc-500">
                    v{info?.version ?? "0.1.0"}
                  </span>
                </p>
                <p className="mt-0.5 text-[11px] leading-relaxed text-zinc-500">
                  System-audio capture, live captions with Deepgram, and notes with OpenAI.
                </p>
              </div>
            </div>
          </div>

          <div className="mt-3.5 rounded-xl border border-white/[0.06] bg-white/[0.02] p-3">
            {confirmQuit ? (
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="min-w-0">
                  <p className="text-xs font-medium text-zinc-100">Quit Echo Notes now?</p>
                  <p className="mt-0.5 text-[11px] leading-relaxed text-zinc-500">
                    {status.state !== "idle" && status.state !== "error"
                      ? "Any active recording is stopped and finished before the app closes."
                      : "The tray icon and global shortcut will stop working until you reopen the app."}
                  </p>
                </div>
                <div className="flex shrink-0 items-center gap-2">
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={quitting}
                    onClick={() => setConfirmQuit(false)}
                  >
                    Cancel
                  </Button>
                  <Button
                    variant="danger"
                    size="sm"
                    loading={quitting}
                    onClick={() => void handleQuit()}
                  >
                    {!quitting ? <Icon name="power" className="h-3.5 w-3.5" /> : null}
                    Quit now
                  </Button>
                </div>
              </div>
            ) : (
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="min-w-0">
                  <p className="text-xs font-medium text-zinc-200">Close button hides to tray</p>
                  <p className="mt-0.5 text-[11px] leading-relaxed text-zinc-500">
                    Clicking the window&apos;s close button keeps Echo Notes running in the tray so
                    shortcuts keep working. Quit from here or the tray menu to exit completely.
                  </p>
                </div>
                <Button
                  variant="dangerGhost"
                  size="sm"
                  onClick={() => setConfirmQuit(true)}
                >
                  <Icon name="power" className="h-3.5 w-3.5" />
                  Quit app…
                </Button>
              </div>
            )}
          </div>
        </Panel>
      </div>
    </div>
  );
}
