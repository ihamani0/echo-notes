import { DEFAULT_MODEL, type AppConfig } from "../../types";
import { ShortcutRecorder } from "../ShortcutRecorder";
import { Field, Panel, PasswordInput, TextInput, cx } from "../ui";

interface GeneralTabProps {
  draft: AppConfig;
  update: (patch: Partial<AppConfig>) => void;
}

function KeyStateBadge({ configured }: { configured: boolean }) {
  return (
    <span
      className={cx(
        "inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10px] font-medium",
        configured
          ? "border-emerald-400/20 bg-emerald-400/[0.08] text-emerald-300"
          : "border-white/[0.08] bg-white/[0.03] text-zinc-500",
      )}
    >
      <span
        className={cx("h-1.5 w-1.5 rounded-full", configured ? "bg-emerald-400" : "bg-zinc-600")}
      />
      {configured ? "Configured" : "Not set"}
    </span>
  );
}

export function GeneralTab({ draft, update }: GeneralTabProps) {
  return (
    <div className="scroll-slim h-full overflow-y-auto px-5 py-4">
      <div className="space-y-3.5">
        <Panel
          title="Transcription"
          description="Live captions come from Deepgram, which transcribes the audio playing on this PC."
        >
          <Field
            label="Deepgram API key"
            htmlFor="deepgram-key"
            action={<KeyStateBadge configured={draft.deepgramApiKey.trim().length > 0} />}
            hint="Create a Deepgram API key in the Deepgram console and paste it here. It is stored only on this computer."
          >
            <PasswordInput
              id="deepgram-key"
              name="deepgram-key"
              placeholder="Paste your Deepgram API key"
              value={draft.deepgramApiKey}
              onChange={(event) => update({ deepgramApiKey: event.target.value })}
              toggleLabel="Deepgram API key"
            />
          </Field>
        </Panel>

        <Panel
          title="Notes"
          description="OpenAI turns each transcript into a summary, key points, and action items."
        >
          <div className="space-y-3.5">
            <Field
              label="OpenAI API key"
              htmlFor="openai-key"
              action={<KeyStateBadge configured={draft.openaiApiKey.trim().length > 0} />}
              hint="Used for notes generation and Screen Assist answers. Leave it empty to record and keep transcripts without notes."
            >
              <PasswordInput
                id="openai-key"
                name="openai-key"
                placeholder="sk-…"
                value={draft.openaiApiKey}
                onChange={(event) => update({ openaiApiKey: event.target.value })}
                toggleLabel="OpenAI API key"
              />
            </Field>
            <Field
              label="OpenAI model"
              htmlFor="openai-model"
              hint={`The chat model used for notes. Defaults to ${DEFAULT_MODEL} if left blank.`}
            >
              <TextInput
                id="openai-model"
                name="openai-model"
                list="openai-models"
                placeholder={DEFAULT_MODEL}
                value={draft.openaiModel}
                onChange={(event) => update({ openaiModel: event.target.value })}
                onBlur={() => {
                  if (!draft.openaiModel.trim()) update({ openaiModel: DEFAULT_MODEL });
                }}
                spellCheck={false}
                autoComplete="off"
              />
              <datalist id="openai-models">
                <option value="gpt-4o-mini" />
                <option value="gpt-4o" />
                <option value="gpt-4.1-mini" />
                <option value="gpt-4.1" />
                <option value="o4-mini" />
              </datalist>
            </Field>
          </div>
        </Panel>

        <Panel
          title="Global shortcut"
          description="Press this combination anywhere in Windows to start or stop recording, even while Echo Notes is in the tray."
        >
          <Field
            label="Toggle recording shortcut"
            hint="Click the box and press your combination. Include Ctrl or Alt, or use a function key (F1–F24)."
          >
            <ShortcutRecorder
              value={draft.globalShortcut}
              onChange={(globalShortcut) => update({ globalShortcut })}
            />
          </Field>
        </Panel>
      </div>
    </div>
  );
}
