import { useCallback, useEffect, useState } from "react";
import * as api from "../../api";
import { errorMessage } from "../../lib/tauri";
import type { AppConfig, AudioDeviceInfo } from "../../types";
import { Icon } from "../Icon";
import { Button, Field, Panel, Spinner, cx } from "../ui";

interface AudioTabProps {
  draft: AppConfig;
  update: (patch: Partial<AppConfig>) => void;
}

const SELECT_CLASS =
  "w-full appearance-none rounded-xl border border-white/10 bg-ink-900/80 py-2.5 pl-3.5 pr-9 text-sm text-zinc-100 shadow-inner shadow-black/20 transition focus:border-indigo-400/70 focus:outline-none focus:ring-2 focus:ring-indigo-500/20 disabled:opacity-50";

export function AudioTab({ draft, update }: AudioTabProps) {
  const [devices, setDevices] = useState<AudioDeviceInfo[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);

  const loadDevices = useCallback(async () => {
    setLoading(true);
    setLoadError(null);
    try {
      const list = await api.listAudioDevices();
      setDevices(list);
    } catch (err) {
      setLoadError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadDevices();
  }, [loadDevices]);

  const savedId = draft.audioDeviceId;
  const selectedDevice = devices?.find((device) => device.id === savedId) ?? null;
  const savedMissing = savedId !== null && devices !== null && !selectedDevice;
  const defaultDevice = devices?.find((device) => device.isDefault) ?? null;

  return (
    <div className="scroll-slim h-full overflow-y-auto px-5 py-4">
      <div className="space-y-3.5">
        <Panel
          title="Audio source"
          description="Choose which playback device Echo Notes listens to. System audio only — never a microphone."
        >
          <Field
            label="Playback device to capture"
            htmlFor="audio-device"
            action={
              <Button
                variant="ghost"
                size="sm"
                className="h-7 rounded-lg px-2 text-[11px]"
                onClick={() => void loadDevices()}
                disabled={loading}
                title="Refresh the list of playback devices"
              >
                <Icon
                  name="refresh"
                  className={cx("h-3.5 w-3.5", loading && "animate-spin")}
                />
                Refresh
              </Button>
            }
            hint="Changes apply to the next recording. The current recording keeps the device it started with."
          >
            <div className="relative">
              <select
                id="audio-device"
                name="audio-device"
                value={savedId ?? ""}
                onChange={(event) => update({ audioDeviceId: event.target.value || null })}
                className={SELECT_CLASS}
                disabled={loading && devices === null}
              >
                <option value="">System default output</option>
                {savedId !== null && (devices === null || savedMissing) ? (
                  <option value={savedId}>
                    {devices === null
                      ? "Saved device (loading…)"
                      : `Saved device (unavailable) — ${savedId.slice(0, 18)}${savedId.length > 18 ? "…" : ""}`}
                  </option>
                ) : null}
                {(devices ?? []).map((device) => (
                  <option key={device.id} value={device.id}>
                    {device.name}
                    {device.isDefault ? " (system default)" : ""}
                  </option>
                ))}
              </select>
              <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-zinc-500">
                {loading ? (
                  <Spinner className="h-3.5 w-3.5" />
                ) : (
                  <Icon name="chevronDown" className="h-4 w-4" />
                )}
              </span>
            </div>
          </Field>

          {loadError ? (
            <div
              role="alert"
              className="mt-3 flex items-start gap-2.5 rounded-xl border border-rose-400/20 bg-rose-500/[0.07] px-3 py-2.5 text-xs leading-relaxed text-rose-200/90"
            >
              <Icon name="alert" className="mt-0.5 h-3.5 w-3.5 shrink-0 text-rose-300" />
              <div className="min-w-0 flex-1">
                <p className="break-words">Could not list playback devices: {loadError}</p>
                <button
                  type="button"
                  onClick={() => void loadDevices()}
                  className="mt-1 rounded-md px-1.5 py-0.5 text-[11px] font-medium text-rose-200 underline-offset-2 transition hover:bg-rose-400/10 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-rose-300/60"
                >
                  Try again
                </button>
              </div>
            </div>
          ) : null}

          {savedMissing ? (
            <div className="mt-3 flex items-start gap-2.5 rounded-xl border border-amber-400/20 bg-amber-400/[0.07] px-3 py-2.5 text-xs leading-relaxed text-amber-100/85">
              <Icon name="alert" className="mt-0.5 h-3.5 w-3.5 shrink-0 text-amber-300" />
              <p className="min-w-0 flex-1">
                The saved device is not connected right now. Pick another output above, or choose{" "}
                <span className="font-medium text-amber-100">System default output</span> before
                recording.
              </p>
            </div>
          ) : null}
        </Panel>

        <div className="grid grid-cols-2 gap-3">
          <div className="rounded-2xl border border-white/[0.07] bg-white/[0.025] p-3.5">
            <p className="flex items-center gap-1.5 text-[11px] font-medium uppercase tracking-wider text-zinc-500">
              <Icon name="volume" className="h-3.5 w-3.5 text-indigo-300/80" />
              System default
            </p>
            <p className="mt-1.5 truncate text-[13px] text-zinc-200" title={defaultDevice?.name ?? undefined}>
              {defaultDevice ? defaultDevice.name : loading ? "Looking for devices…" : "No output device found"}
            </p>
            <p className="mt-1 text-[11px] leading-relaxed text-zinc-500">
              Follows whatever Windows is currently playing through, including when you switch outputs
              mid-recording.
            </p>
          </div>
          <div className="rounded-2xl border border-white/[0.07] bg-white/[0.025] p-3.5">
            <p className="flex items-center gap-1.5 text-[11px] font-medium uppercase tracking-wider text-zinc-500">
              <Icon name="monitor" className="h-3.5 w-3.5 text-indigo-300/80" />
              Selected source
            </p>
            <p className="mt-1.5 truncate text-[13px] text-zinc-200">
              {savedId === null
                ? "System default output"
                : selectedDevice
                  ? selectedDevice.name
                  : "Saved device (unavailable)"}
            </p>
            <p className="mt-1 text-[11px] leading-relaxed text-zinc-500">
              {savedId === null
                ? "Recommended for most people. Echo Notes follows the default playback device."
                : "Pinned to one playback device. If it is disconnected, recording stops with an error until you pick another."}
            </p>
          </div>
        </div>

        <Panel title="How capture works">
          <ul className="space-y-2 text-xs leading-relaxed text-zinc-400">
            <li className="flex gap-2.5">
              <span className="mt-[7px] h-1 w-1 shrink-0 rounded-full bg-indigo-300/80" />
              <span>
                Echo Notes records the sound your PC plays using WASAPI loopback. It never opens a
                microphone.
              </span>
            </li>
            <li className="flex gap-2.5">
              <span className="mt-[7px] h-1 w-1 shrink-0 rounded-full bg-indigo-300/80" />
              <span>
                Speech is detected locally with Silero VAD, so silence is skipped before audio is sent
                to Deepgram for transcription.
              </span>
            </li>
            <li className="flex gap-2.5">
              <span className="mt-[7px] h-1 w-1 shrink-0 rounded-full bg-indigo-300/80" />
              <span>
                Audio is captured in the background and stays active while the windows are hidden to
                the tray.
              </span>
            </li>
          </ul>
        </Panel>
      </div>
    </div>
  );
}
