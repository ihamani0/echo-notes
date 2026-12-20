import { useState } from "react";
import * as api from "../../api";
import { prettyShortcut } from "../../lib/format";
import { errorMessage } from "../../lib/tauri";
import { useAppStore } from "../../store";
import {
  DEFAULT_CAPTURE_FPS,
  DEFAULT_DEDUPE_THRESHOLD,
  DEFAULT_JPEG_QUALITY,
  DEFAULT_PAGES_MAX,
  DEFAULT_SCREEN_ADD_PAGE_HOTKEY,
  DEFAULT_SCREEN_CAPTURE_HOTKEY,
  DEFAULT_SCREEN_LOOP_HOTKEY,
  DEFAULT_SCREEN_MODE_HOTKEY,
  DEFAULT_SCREEN_SOLVE_HOTKEY,
  DEFAULT_VISION_DETAIL,
  DEFAULT_VISION_MAX_TOKENS,
  DEFAULT_VISION_MODEL,
  DEFAULT_VISION_PROMPT,
  PAGES_MAX_LIMIT,
  type AppConfig,
  type ScreenConfig,
} from "../../types";
import { Icon } from "../Icon";
import { ShortcutRecorder } from "../ShortcutRecorder";
import { Button, Field, Panel, Textarea, TextInput, ToggleRow } from "../ui";

interface ScreenTabProps {
  draft: AppConfig;
  update: (patch: Partial<AppConfig>) => void;
}

type ScreenAction = "open" | "exit" | "capture";

const FPS_OPTIONS: { value: number; label: string }[] = [
  { value: 0.5, label: "Every 2 seconds (0.5 fps)" },
  { value: 1, label: "Every second (1 fps)" },
  { value: 2, label: "Every 0.5 seconds (2 fps)" },
  { value: 4, label: "Every 0.25 seconds (4 fps)" },
];

const DETAIL_OPTIONS: { value: string; label: string }[] = [
  { value: "low", label: "Low — faster, fewer image tokens" },
  { value: "high", label: "High — finer detail" },
  { value: "auto", label: "Auto — let OpenAI choose" },
];

const SELECT_CLASS =
  "w-full appearance-none rounded-xl border border-white/10 bg-ink-900/80 py-2.5 pl-3.5 pr-9 text-sm text-zinc-100 shadow-inner shadow-black/20 transition focus:border-indigo-400/70 focus:outline-none focus:ring-2 focus:ring-indigo-500/20 disabled:opacity-50";

const JPEG_MIN = 30;
const JPEG_MAX = 90;
const DEDUPE_MIN = 0;
const DEDUPE_MAX = 32;
const TOKENS_MIN = 50;
const TOKENS_MAX = 1000;

function clampInt(value: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(value)) return fallback;
  return Math.min(max, Math.max(min, Math.round(value)));
}

export function ScreenTab({ draft, update }: ScreenTabProps) {
  const pushToast = useAppStore((state) => state.pushToast);
  const overlayMode = useAppStore((state) => state.overlayMode);
  const [busy, setBusy] = useState<ScreenAction | null>(null);

  const updateScreen = (patch: Partial<ScreenConfig>) => {
    update({ screen: { ...draft.screen, ...patch } });
  };

  const openScreenAssist = async () => {
    if (busy) return;
    setBusy("open");
    try {
      await api.enterScreenAssist();
      useAppStore.getState().applyOverlayMode("screen");
    } catch (err) {
      pushToast("error", errorMessage(err));
    } finally {
      setBusy(null);
    }
  };

  const exitScreenAssist = async () => {
    if (busy) return;
    setBusy("exit");
    try {
      await api.exitScreenAssist();
      useAppStore.getState().applyOverlayMode("notes");
    } catch (err) {
      pushToast("error", errorMessage(err));
    } finally {
      setBusy(null);
    }
  };

  const testCapture = async () => {
    if (busy) return;
    setBusy("capture");
    try {
      const dto = await api.captureScreen();
      const kb = Math.max(1, Math.round((dto.pngBase64.length * 3) / 4 / 1024));
      pushToast("success", `Capture works: ${dto.width}×${dto.height} PNG, ${kb} KB.`);
    } catch (err) {
      pushToast("error", errorMessage(err));
    } finally {
      setBusy(null);
    }
  };

  const fps = draft.screen.captureFps;
  const fpsIsListed = FPS_OPTIONS.some((option) => option.value === fps);
  const detail = draft.screen.visionDetail.trim().toLowerCase() || DEFAULT_VISION_DETAIL;
  const detailIsListed = DETAIL_OPTIONS.some((option) => option.value === detail);
  const promptIsDefault =
    draft.screen.visionPrompt.trim().length === 0 ||
    draft.screen.visionPrompt === DEFAULT_VISION_PROMPT;
  const hasOpenAiKey = draft.openaiApiKey.trim().length > 0;

  return (
    <div className="scroll-slim h-full overflow-y-auto px-5 py-4">
      <div className="space-y-3.5">
        <Panel
          title="Screen Assist"
          description="Capture the primary display as JPEG and send it to an OpenAI multimodal model. Answers stream into a compact floating card that stays click-through until you hover over it."
        >
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="primary"
              size="md"
              loading={busy === "open"}
              disabled={busy !== null && busy !== "open"}
              onClick={() => void openScreenAssist()}
            >
              {busy !== "open" ? <Icon name="monitor" className="h-4 w-4" /> : null}
              Open Screen Assist
            </Button>
            {overlayMode === "screen" ? (
              <Button
                variant="secondary"
                size="md"
                loading={busy === "exit"}
                disabled={busy !== null && busy !== "exit"}
                onClick={() => void exitScreenAssist()}
              >
                {busy !== "exit" ? <Icon name="x" className="h-4 w-4" /> : null}
                Exit Screen Assist
              </Button>
            ) : null}
            <Button
              variant="secondary"
              size="md"
              loading={busy === "capture"}
              disabled={busy !== null && busy !== "capture"}
              onClick={() => void testCapture()}
              title="Capture the primary display and report the frame size"
            >
              {busy !== "capture" ? <Icon name="eye" className="h-4 w-4" /> : null}
              Test capture
            </Button>
          </div>

          {!hasOpenAiKey ? (
            <div className="mt-3 flex items-start gap-2.5 rounded-xl border border-amber-400/20 bg-amber-400/[0.06] px-3 py-2 text-[11px] leading-relaxed text-amber-100/85">
              <Icon name="alert" className="mt-0.5 h-3.5 w-3.5 shrink-0 text-amber-300" />
              <p>
                Add an OpenAI API key on the General tab to receive Screen Assist answers.
                Capture still works without it.
              </p>
            </div>
          ) : null}

          <ul className="mt-3.5 space-y-2 text-xs leading-relaxed text-zinc-400">
            <li className="flex gap-2.5">
              <span className="mt-[7px] h-1 w-1 shrink-0 rounded-full bg-indigo-300/80" />
              <span>
                Captures the primary display on Windows 10/11, scales it to at most 1600 px on the
                long edge, and encodes it as a JPEG before sending it to OpenAI. Captures are never
                shown full-screen.
              </span>
            </li>
            <li className="flex gap-2.5">
              <span className="mt-[7px] h-1 w-1 shrink-0 rounded-full bg-indigo-300/80" />
              <span>
                The compact card stays click-through and becomes interactive only while the cursor
                is over it. Drag the card by its header to move it; its position is remembered
                between sessions.
              </span>
            </li>
            <li className="flex gap-2.5">
              <span className="mt-[7px] h-1 w-1 shrink-0 rounded-full bg-indigo-300/80" />
              <span>
                Add page captures another screen and appends it to Pages, up to the Pages limit.
                Solve pages sends every collected Page to the model together. Capture &amp; solve
                clears Pages first.
              </span>
            </li>
            <li className="flex gap-2.5">
              <span className="mt-[7px] h-1 w-1 shrink-0 rounded-full bg-indigo-300/80" />
              <span>
                The screen loop captures on a timer, compares a 64-bit difference hash with the
                previous frame, and only asks the vision model when the screen changes and
                Auto-solve is on.
              </span>
            </li>
          </ul>
        </Panel>

        <Panel
          title="Shortcuts"
          description="Global shortcuts that work anywhere in Windows while Echo Notes is running in the tray."
        >
          <div className="space-y-4">
            <Field
              label="Capture &amp; solve"
              hint={`Clears Pages, captures the primary display, and streams a fresh answer. Defaults to ${prettyShortcut(DEFAULT_SCREEN_CAPTURE_HOTKEY)}.`}
            >
              <ShortcutRecorder
                value={draft.screen.captureHotkey}
                onChange={(captureHotkey) => updateScreen({ captureHotkey })}
                defaultValue={DEFAULT_SCREEN_CAPTURE_HOTKEY}
                label="capture and solve shortcut"
              />
            </Field>
            <Field
              label="Add page"
              hint={`Captures the primary display and appends it to Pages without calling the vision model. Defaults to ${prettyShortcut(DEFAULT_SCREEN_ADD_PAGE_HOTKEY)}.`}
            >
              <ShortcutRecorder
                value={draft.screen.addPageHotkey}
                onChange={(addPageHotkey) => updateScreen({ addPageHotkey })}
                defaultValue={DEFAULT_SCREEN_ADD_PAGE_HOTKEY}
                label="add page shortcut"
              />
            </Field>
            <Field
              label="Solve pages"
              hint={`Sends the Pages currently collected to the vision model together. Defaults to ${prettyShortcut(DEFAULT_SCREEN_SOLVE_HOTKEY)}.`}
            >
              <ShortcutRecorder
                value={draft.screen.solveHotkey}
                onChange={(solveHotkey) => updateScreen({ solveHotkey })}
                defaultValue={DEFAULT_SCREEN_SOLVE_HOTKEY}
                label="solve pages shortcut"
              />
            </Field>
            <Field
              label="Toggle Screen Assist"
              hint={`Switches between the Screen Assist card and the notes overlay. Defaults to ${prettyShortcut(DEFAULT_SCREEN_MODE_HOTKEY)}.`}
            >
              <ShortcutRecorder
                value={draft.screen.modeHotkey}
                onChange={(modeHotkey) => updateScreen({ modeHotkey })}
                defaultValue={DEFAULT_SCREEN_MODE_HOTKEY}
                label="Screen Assist mode shortcut"
              />
            </Field>
            <Field
              label="Toggle screen loop"
              hint={`Starts or stops periodic capture and solve while Screen Assist is open. Defaults to ${prettyShortcut(DEFAULT_SCREEN_LOOP_HOTKEY)}.`}
            >
              <ShortcutRecorder
                value={draft.screen.loopHotkey}
                onChange={(loopHotkey) => updateScreen({ loopHotkey })}
                defaultValue={DEFAULT_SCREEN_LOOP_HOTKEY}
                label="screen loop shortcut"
              />
            </Field>
          </div>
        </Panel>

        <Panel
          title="Capture"
          description="Control the Pages limit, the JPEG sent to OpenAI, and how the screen loop detects changes."
        >
          <div className="space-y-4">
            <Field
              label="Pages limit"
              htmlFor="screen-pages-max"
              hint={`Maximum number of Pages kept in one request, from 1 to ${PAGES_MAX_LIMIT}. Defaults to ${DEFAULT_PAGES_MAX}; out-of-range values are adjusted when you save.`}
            >
              <TextInput
                id="screen-pages-max"
                name="screen-pages-max"
                type="number"
                inputMode="numeric"
                min={1}
                max={PAGES_MAX_LIMIT}
                step={1}
                value={draft.screen.pagesMax}
                onChange={(event) => {
                  const next = event.target.valueAsNumber;
                  if (Number.isFinite(next)) updateScreen({ pagesMax: Math.round(next) });
                }}
                onBlur={() =>
                  updateScreen({
                    pagesMax: clampInt(draft.screen.pagesMax, 1, PAGES_MAX_LIMIT, DEFAULT_PAGES_MAX),
                  })
                }
                className="max-w-[220px] tabular-nums"
              />
            </Field>

            <ToggleRow
              title="Auto-solve in the screen loop"
              description="When on, the screen loop asks the vision model about each changed frame. When off, it only captures and updates the header thumbnail."
              checked={draft.screen.autoSolve}
              onChange={(autoSolve) => updateScreen({ autoSolve })}
              icon={<Icon name="refresh" className="h-3.5 w-3.5" />}
            />

            <Field
              label="Capture rate"
              htmlFor="screen-fps"
              hint="How often the screen loop captures the primary display while it is running."
            >
              <div className="relative">
                <select
                  id="screen-fps"
                  name="screen-fps"
                  value={String(fps)}
                  onChange={(event) =>
                    updateScreen({ captureFps: Number(event.target.value) })
                  }
                  className={SELECT_CLASS}
                >
                  {!fpsIsListed ? (
                    <option value={String(fps)}>Saved rate ({fps} fps)</option>
                  ) : null}
                  {FPS_OPTIONS.map((option) => (
                    <option key={option.value} value={String(option.value)}>
                      {option.label}
                      {option.value === DEFAULT_CAPTURE_FPS ? " — default" : ""}
                    </option>
                  ))}
                </select>
                <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-zinc-500">
                  <Icon name="chevronDown" className="h-4 w-4" />
                </span>
              </div>
            </Field>

            <Field
              label="JPEG quality"
              htmlFor="screen-jpeg-quality"
              hint={`JPEG quality for the image sent to OpenAI, from ${JPEG_MIN} to ${JPEG_MAX}. Defaults to ${DEFAULT_JPEG_QUALITY}; out-of-range values are adjusted when you save.`}
            >
              <TextInput
                id="screen-jpeg-quality"
                name="screen-jpeg-quality"
                type="number"
                inputMode="numeric"
                min={JPEG_MIN}
                max={JPEG_MAX}
                step={5}
                value={draft.screen.jpegQuality}
                onChange={(event) => {
                  const next = event.target.valueAsNumber;
                  if (Number.isFinite(next)) updateScreen({ jpegQuality: Math.round(next) });
                }}
                onBlur={() =>
                  updateScreen({
                    jpegQuality: clampInt(
                      draft.screen.jpegQuality,
                      JPEG_MIN,
                      JPEG_MAX,
                      DEFAULT_JPEG_QUALITY,
                    ),
                  })
                }
                className="max-w-[220px] tabular-nums"
              />
            </Field>

            <Field
              label="Change threshold"
              htmlFor="screen-dedupe"
              hint={`Maximum 64-bit difference-hash distance that still counts as the same frame, from ${DEDUPE_MIN} to ${DEDUPE_MAX}. Defaults to ${DEFAULT_DEDUPE_THRESHOLD}.`}
            >
              <TextInput
                id="screen-dedupe"
                name="screen-dedupe"
                type="number"
                inputMode="numeric"
                min={DEDUPE_MIN}
                max={DEDUPE_MAX}
                step={1}
                value={draft.screen.dedupeThreshold}
                onChange={(event) => {
                  const next = event.target.valueAsNumber;
                  if (Number.isFinite(next)) updateScreen({ dedupeThreshold: Math.round(next) });
                }}
                onBlur={() =>
                  updateScreen({
                    dedupeThreshold: clampInt(
                      draft.screen.dedupeThreshold,
                      DEDUPE_MIN,
                      DEDUPE_MAX,
                      DEFAULT_DEDUPE_THRESHOLD,
                    ),
                  })
                }
                className="max-w-[220px] tabular-nums"
              />
            </Field>
          </div>
        </Panel>

        <Panel
          title="Vision"
          description="OpenAI reads each captured Page and streams an answer. Uses the OpenAI API key from the General tab."
          action={
            !promptIsDefault ? (
              <Button
                variant="ghost"
                size="sm"
                className="h-7 rounded-lg px-2 text-[11px]"
                onClick={() => updateScreen({ visionPrompt: DEFAULT_VISION_PROMPT })}
                title="Restore the built-in Screen Assist prompt"
              >
                <Icon name="reset" className="h-3.5 w-3.5" />
                Reset default
              </Button>
            ) : null
          }
        >
          <div className="space-y-4">
            <Field
              label="Vision model"
              htmlFor="screen-vision-model"
              hint={`OpenAI multimodal model used for Screen Assist. Defaults to ${DEFAULT_VISION_MODEL}.`}
            >
              <TextInput
                id="screen-vision-model"
                name="screen-vision-model"
                value={draft.screen.visionModel}
                placeholder={DEFAULT_VISION_MODEL}
                onChange={(event) => updateScreen({ visionModel: event.target.value })}
                onBlur={() => {
                  if (!draft.screen.visionModel.trim()) {
                    updateScreen({ visionModel: DEFAULT_VISION_MODEL });
                  }
                }}
                className="max-w-[320px]"
              />
            </Field>

            <Field
              label="Image detail"
              htmlFor="screen-vision-detail"
              hint="Passed to OpenAI as the image detail hint. Low is fastest and uses fewer tokens."
            >
              <div className="relative max-w-[320px]">
                <select
                  id="screen-vision-detail"
                  name="screen-vision-detail"
                  value={detail}
                  onChange={(event) => updateScreen({ visionDetail: event.target.value })}
                  className={SELECT_CLASS}
                >
                  {!detailIsListed ? (
                    <option value={detail}>Saved detail — {detail}</option>
                  ) : null}
                  {DETAIL_OPTIONS.map((option) => (
                    <option key={option.value} value={option.value}>
                      {option.label}
                      {option.value === DEFAULT_VISION_DETAIL ? " — default" : ""}
                    </option>
                  ))}
                </select>
                <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-zinc-500">
                  <Icon name="chevronDown" className="h-4 w-4" />
                </span>
              </div>
            </Field>

            <Field
              label="Max answer tokens"
              htmlFor="screen-max-tokens"
              hint={`Upper bound on tokens returned for each answer, from ${TOKENS_MIN} to ${TOKENS_MAX}. Defaults to ${DEFAULT_VISION_MAX_TOKENS}.`}
            >
              <TextInput
                id="screen-max-tokens"
                name="screen-max-tokens"
                type="number"
                inputMode="numeric"
                min={TOKENS_MIN}
                max={TOKENS_MAX}
                step={50}
                value={draft.screen.maxTokens}
                onChange={(event) => {
                  const next = event.target.valueAsNumber;
                  if (Number.isFinite(next)) updateScreen({ maxTokens: Math.round(next) });
                }}
                onBlur={() =>
                  updateScreen({
                    maxTokens: clampInt(
                      draft.screen.maxTokens,
                      TOKENS_MIN,
                      TOKENS_MAX,
                      DEFAULT_VISION_MAX_TOKENS,
                    ),
                  })
                }
                className="max-w-[220px] tabular-nums"
              />
            </Field>

            <Field
              label="Vision prompt"
              htmlFor="screen-vision-prompt"
              hint="The system instruction sent with every captured frame. Leaving this blank restores the default prompt when you save."
            >
              <Textarea
                id="screen-vision-prompt"
                name="screen-vision-prompt"
                aria-label="Vision prompt"
                rows={8}
                value={draft.screen.visionPrompt}
                placeholder={DEFAULT_VISION_PROMPT}
                onChange={(event) => updateScreen({ visionPrompt: event.target.value })}
                className="scroll-slim min-h-[152px] text-xs leading-relaxed"
                spellCheck
              />
            </Field>
          </div>
        </Panel>
      </div>
    </div>
  );
}
