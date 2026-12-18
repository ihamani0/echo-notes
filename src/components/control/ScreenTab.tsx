import { useState } from "react";
import * as api from "../../api";
import { prettyShortcut } from "../../lib/format";
import { errorMessage } from "../../lib/tauri";
import { useAppStore } from "../../store";
import {
  DEFAULT_QA_PROMPT,
  DEFAULT_SCREEN_APPEND_HOTKEY,
  DEFAULT_SCREEN_CAPTURE_HOTKEY,
  DEFAULT_SCREEN_FPS,
  DEFAULT_SCREEN_LANGUAGE,
  DEFAULT_SCREEN_MAX_CHARS,
  DEFAULT_SCREEN_MODE_HOTKEY,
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

const MIN_BUFFER_CHARS = 500;
const MAX_BUFFER_CHARS = 10000;

const SELECT_CLASS =
  "w-full appearance-none rounded-xl border border-white/10 bg-ink-900/80 py-2.5 pl-3.5 pr-9 text-sm text-zinc-100 shadow-inner shadow-black/20 transition focus:border-indigo-400/70 focus:outline-none focus:ring-2 focus:ring-indigo-500/20 disabled:opacity-50";

const FPS_OPTIONS: { value: number; label: string }[] = [
  { value: 0.5, label: "Every 2 seconds (0.5 fps)" },
  { value: 1, label: "Every second (1 fps)" },
  { value: 2, label: "Every 0.5 seconds (2 fps)" },
];

const OCR_LANGUAGES: { value: string; label: string }[] = [
  { value: "en-US", label: "English (United States)" },
  { value: "en-GB", label: "English (United Kingdom)" },
  { value: "fr-FR", label: "French (France)" },
  { value: "de-DE", label: "German (Germany)" },
  { value: "es-ES", label: "Spanish (Spain)" },
  { value: "it-IT", label: "Italian (Italy)" },
  { value: "pt-BR", label: "Portuguese (Brazil)" },
  { value: "ja-JP", label: "Japanese (Japan)" },
  { value: "zh-Hans-CN", label: "Chinese (Simplified, China)" },
  { value: "zh-Hant-TW", label: "Chinese (Traditional, Taiwan)" },
];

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

  const fps = draft.screen.autoRefreshFps;
  const fpsIsListed = FPS_OPTIONS.some((option) => option.value === fps);
  const language = draft.screen.ocrLanguage.trim() || DEFAULT_SCREEN_LANGUAGE;
  const languageIsListed = OCR_LANGUAGES.some((option) => option.value === language);
  const qaPromptIsDefault =
    draft.screen.qaPrompt.trim().length === 0 || draft.screen.qaPrompt === DEFAULT_QA_PROMPT;
  const hasOpenAiKey = draft.openaiApiKey.trim().length > 0;

  return (
    <div className="scroll-slim h-full overflow-y-auto px-5 py-4">
      <div className="space-y-3.5">
        <Panel
          title="Screen Assist"
          description="Capture the primary display, recognize on-screen text with Windows OCR, and stream a Visual Q&A answer inside a full-screen overlay."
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
                Add an OpenAI API key on the General tab to receive Visual Q&amp;A answers.
                Capture, OCR, and word highlights work without it.
              </p>
            </div>
          ) : null}

          <ul className="mt-3.5 space-y-2 text-xs leading-relaxed text-zinc-400">
            <li className="flex gap-2.5">
              <span className="mt-[7px] h-1 w-1 shrink-0 rounded-full bg-indigo-300/80" />
              <span>
                Captures the primary display on Windows 10/11 and recognizes on-screen text with
                the built-in Windows OCR engine.
              </span>
            </li>
            <li className="flex gap-2.5">
              <span className="mt-[7px] h-1 w-1 shrink-0 rounded-full bg-indigo-300/80" />
              <span>
                The overlay shows the captured frame with word highlights, a cursor-following
                answer card, and controls for Coding, Solve, Add page, Reset, and Exit.
              </span>
            </li>
            <li className="flex gap-2.5">
              <span className="mt-[7px] h-1 w-1 shrink-0 rounded-full bg-indigo-300/80" />
              <span>
                Test capture checks primary-display capture and reports the frame size without
                running OCR or sending anything to OpenAI.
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
              label="Capture & solve"
              hint={`Captures the primary display, recognizes text, and starts a fresh answer. Defaults to ${prettyShortcut(DEFAULT_SCREEN_CAPTURE_HOTKEY)}.`}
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
              hint={`Captures another page and includes it with the current pages in the next answer. Defaults to ${prettyShortcut(DEFAULT_SCREEN_APPEND_HOTKEY)}.`}
            >
              <ShortcutRecorder
                value={draft.screen.appendHotkey}
                onChange={(appendHotkey) => updateScreen({ appendHotkey })}
                defaultValue={DEFAULT_SCREEN_APPEND_HOTKEY}
                label="add page shortcut"
              />
            </Field>
            <Field
              label="Toggle Screen Assist"
              hint={`Switches between the Screen Assist overlay and the notes overlay. Defaults to ${prettyShortcut(DEFAULT_SCREEN_MODE_HOTKEY)}.`}
            >
              <ShortcutRecorder
                value={draft.screen.modeHotkey}
                onChange={(modeHotkey) => updateScreen({ modeHotkey })}
                defaultValue={DEFAULT_SCREEN_MODE_HOTKEY}
                label="Screen Assist mode shortcut"
              />
            </Field>
          </div>
        </Panel>

        <Panel
          title="Capture & OCR"
          description="Control how the overlay refreshes the captured frame and which language Windows OCR prefers."
        >
          <div className="space-y-4">
            <Field
              label="Auto-refresh rate"
              htmlFor="screen-fps"
              hint="How often the captured frame behind the overlay refreshes while Screen Assist is open."
            >
              <div className="relative">
                <select
                  id="screen-fps"
                  name="screen-fps"
                  value={String(fps)}
                  onChange={(event) =>
                    updateScreen({ autoRefreshFps: Number(event.target.value) })
                  }
                  className={SELECT_CLASS}
                >
                  {!fpsIsListed ? (
                    <option value={String(fps)}>Saved rate ({fps} fps)</option>
                  ) : null}
                  {FPS_OPTIONS.map((option) => (
                    <option key={option.value} value={String(option.value)}>
                      {option.label}
                      {option.value === DEFAULT_SCREEN_FPS ? " — default" : ""}
                    </option>
                  ))}
                </select>
                <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-zinc-500">
                  <Icon name="chevronDown" className="h-4 w-4" />
                </span>
              </div>
            </Field>

            <Field
              label="OCR language"
              htmlFor="screen-ocr-language"
              hint="Preferred Windows OCR language tag. Install the matching language pack and OCR feature in Windows Settings if recognition is unavailable; Echo Notes falls back to your Windows profile languages."
            >
              <div className="relative">
                <select
                  id="screen-ocr-language"
                  name="screen-ocr-language"
                  value={language}
                  onChange={(event) => updateScreen({ ocrLanguage: event.target.value })}
                  className={SELECT_CLASS}
                >
                  {!languageIsListed ? (
                    <option value={language}>Saved language — {language}</option>
                  ) : null}
                  {OCR_LANGUAGES.map((option) => (
                    <option key={option.value} value={option.value}>
                      {option.label} ({option.value})
                      {option.value === DEFAULT_SCREEN_LANGUAGE ? " — default" : ""}
                    </option>
                  ))}
                </select>
                <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-zinc-500">
                  <Icon name="chevronDown" className="h-4 w-4" />
                </span>
              </div>
            </Field>

            <Field
              label="OCR buffer limit"
              htmlFor="screen-max-chars"
              hint={`Maximum recognized characters kept across pages, from ${MIN_BUFFER_CHARS} to ${MAX_BUFFER_CHARS.toLocaleString("en-US")}. Defaults to ${DEFAULT_SCREEN_MAX_CHARS.toLocaleString("en-US")}. Out-of-range values are adjusted when you save.`}
            >
              <TextInput
                id="screen-max-chars"
                name="screen-max-chars"
                type="number"
                inputMode="numeric"
                min={MIN_BUFFER_CHARS}
                max={MAX_BUFFER_CHARS}
                step={100}
                value={draft.screen.ocrBufferMaxChars}
                onChange={(event) => {
                  const next = event.target.valueAsNumber;
                  if (Number.isFinite(next)) {
                    updateScreen({ ocrBufferMaxChars: Math.round(next) });
                  }
                }}
                onBlur={() => {
                  const current = Number.isFinite(draft.screen.ocrBufferMaxChars)
                    ? Math.round(draft.screen.ocrBufferMaxChars)
                    : DEFAULT_SCREEN_MAX_CHARS;
                  const clamped = Math.min(
                    MAX_BUFFER_CHARS,
                    Math.max(MIN_BUFFER_CHARS, current),
                  );
                  if (clamped !== draft.screen.ocrBufferMaxChars) {
                    updateScreen({ ocrBufferMaxChars: clamped });
                  }
                }}
                className="max-w-[220px] tabular-nums"
              />
            </Field>

            <ToggleRow
              title="Show word highlights"
              description="Draw subtle boxes over text recognized on the captured frame."
              checked={draft.screen.showWordHighlights}
              onChange={(showWordHighlights) => updateScreen({ showWordHighlights })}
              icon={<Icon name="eye" className="h-3.5 w-3.5" />}
            />
          </div>
        </Panel>

        <Panel
          title="Visual Q&A"
          description="OpenAI reads each captured frame and its recognized text to stream an answer. Uses the OpenAI key and model from the General tab."
          action={
            !qaPromptIsDefault ? (
              <Button
                variant="ghost"
                size="sm"
                className="h-7 rounded-lg px-2 text-[11px]"
                onClick={() => updateScreen({ qaPrompt: DEFAULT_QA_PROMPT })}
                title="Restore the built-in Visual Q&A prompt"
              >
                <Icon name="reset" className="h-3.5 w-3.5" />
                Reset default
              </Button>
            ) : null
          }
        >
          <div className="space-y-4">
            <ToggleRow
              title="Auto-solve on capture"
              description="After each automatic frame refresh, also capture a fresh page and stream an answer. Leave this off to get answers only when you press Solve or use the shortcut."
              checked={draft.screen.autoSolve}
              onChange={(autoSolve) => updateScreen({ autoSolve })}
              icon={<Icon name="sparkles" className="h-3.5 w-3.5" />}
            />

            <Field
              label="Visual Q&A prompt"
              htmlFor="screen-qa-prompt"
              hint="The system instruction sent with each captured frame. {{text}} is replaced with the recognized screen text. Leaving this blank restores the default prompt when you save."
            >
              <Textarea
                id="screen-qa-prompt"
                name="screen-qa-prompt"
                aria-label="Visual Q&A prompt"
                rows={8}
                value={draft.screen.qaPrompt}
                placeholder={DEFAULT_QA_PROMPT}
                onChange={(event) => updateScreen({ qaPrompt: event.target.value })}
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
