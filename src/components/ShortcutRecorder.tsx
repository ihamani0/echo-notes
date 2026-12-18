import { Fragment, useEffect, useRef, useState } from "react";
import { prettyShortcut } from "../lib/format";
import { DEFAULT_SHORTCUT } from "../types";
import { Icon } from "./Icon";
import { Button, Kbd, cx } from "./ui";

interface ShortcutRecorderProps {
  value: string;
  onChange: (value: string) => void;
  /** Shortcut restored by the reset button. Defaults to the recording shortcut. */
  defaultValue?: string;
  /** Accessible name for this shortcut field, e.g. "global shortcut". */
  label?: string;
}

const MODIFIER_CODES = new Set([
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "AltGraph",
  "ShiftLeft",
  "ShiftRight",
  "MetaLeft",
  "MetaRight",
  "OSLeft",
  "OSRight",
]);

// Tokens accepted by Tauri's shortcut parser (keyboard-types `Code` names).
const ALLOWED_CODE =
  /^(?:Key[A-Z]|Digit[0-9]|F(?:[1-9]|1[0-9]|2[0-4])|Space|Tab|Enter|Backspace|Delete|Insert|Home|End|PageUp|PageDown|Arrow(?:Up|Down|Left|Right)|Minus|Equal|BracketLeft|BracketRight|Backslash|Semicolon|Quote|Comma|Period|Slash|Backquote|CapsLock|NumLock|ScrollLock|PrintScreen|Pause|Numpad[0-9]|Numpad(?:Add|Subtract|Multiply|Divide|Decimal|Enter|Equal))$/;

interface ModifierState {
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

function modifierTokens(event: ModifierState): string[] {
  const tokens: string[] = [];
  if (event.ctrlKey) tokens.push("CommandOrControl");
  if (event.altKey) tokens.push("Alt");
  if (event.shiftKey) tokens.push("Shift");
  if (event.metaKey) tokens.push("Super");
  return tokens;
}

function Keycaps({ parts }: { parts: string[] }) {
  return (
    <span className="flex min-w-0 flex-wrap items-center gap-1">
      {parts.map((part, index) => (
        <Fragment key={`${part}-${index}`}>
          {index > 0 ? <span className="text-[11px] text-zinc-600">+</span> : null}
          <Kbd className="h-6 min-w-[24px] px-1.5 text-[11px]">{part}</Kbd>
        </Fragment>
      ))}
    </span>
  );
}

export function ShortcutRecorder({
  value,
  onChange,
  defaultValue = DEFAULT_SHORTCUT,
  label,
}: ShortcutRecorderProps) {
  const [recording, setRecording] = useState(false);
  const [pending, setPending] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  useEffect(() => {
    if (!recording) return;

    const cancel = () => {
      setRecording(false);
      setPending([]);
      setError(null);
    };

    const onKeyDown = (event: KeyboardEvent) => {
      // Capture phase + immediate stop so browser/WebView shortcuts (Ctrl+S,
      // Ctrl+R, ...) are recorded instead of triggering app or page actions.
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.repeat) return;

      if (event.code === "Escape" || event.key === "Escape") {
        cancel();
        return;
      }

      if (MODIFIER_CODES.has(event.code)) {
        setError(null);
        setPending(modifierTokens(event));
        return;
      }

      const mods = modifierTokens(event);
      setPending(mods);

      if (!ALLOWED_CODE.test(event.code)) {
        setError("That key can't be used in a shortcut. Try a letter, number, or function key.");
        return;
      }

      const isFunctionKey = /^F(?:[1-9]|1[0-9]|2[0-4])$/.test(event.code);
      const hasModifier = event.ctrlKey || event.altKey || event.metaKey;
      if (!hasModifier && !isFunctionKey) {
        setError("Add Ctrl or Alt to the key, or use a function key (F1–F24) on its own.");
        return;
      }

      const combo = [...mods, event.code].join("+");
      setRecording(false);
      setPending([]);
      setError(null);
      onChangeRef.current(combo);
    };

    const onKeyUp = (event: KeyboardEvent) => {
      if (
        MODIFIER_CODES.has(event.code) ||
        event.ctrlKey ||
        event.altKey ||
        event.shiftKey ||
        event.metaKey
      ) {
        event.preventDefault();
        event.stopImmediatePropagation();
      }
      setPending(modifierTokens(event));
    };

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    window.addEventListener("blur", cancel);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
      window.removeEventListener("blur", cancel);
    };
  }, [recording]);

  const startRecording = () => {
    setError(null);
    setPending([]);
    setRecording(true);
  };

  const formatParts = recording
    ? pending.length > 0
      ? prettyShortcut(pending.join("+")).split(" + ")
      : []
    : prettyShortcut(value).split(" + ");

  return (
    <div className="space-y-2">
      <div className="flex items-center gap-2">
        <button
          type="button"
          aria-label={
            recording
              ? label
                ? `Recording ${label}. Press Esc to cancel.`
                : "Recording shortcut. Press Esc to cancel."
              : `Change ${label ?? "global shortcut"}`
          }
          aria-pressed={recording}
          onClick={() => {
            if (recording) {
              setRecording(false);
              setPending([]);
              setError(null);
            } else {
              startRecording();
            }
          }}
          onBlur={() => {
            if (recording) {
              setRecording(false);
              setPending([]);
              setError(null);
            }
          }}
          className={cx(
            "flex h-11 min-w-0 flex-1 items-center gap-2 rounded-xl border px-3 text-left transition",
            "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-indigo-400/70 focus-visible:ring-offset-2 focus-visible:ring-offset-ink-950",
            recording
              ? "border-indigo-400/70 bg-indigo-500/[0.08] shadow-[0_0_0_3px_rgba(99,102,241,0.16)]"
              : "border-white/10 bg-ink-900/80 hover:border-white/20 hover:bg-ink-850",
          )}
        >
          {formatParts.length > 0 ? (
            <Keycaps parts={formatParts} />
          ) : (
            <>
              <span className="relative flex h-2 w-2 shrink-0">
                <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-indigo-400 opacity-60" />
                <span className="relative inline-flex h-2 w-2 rounded-full bg-indigo-400" />
              </span>
              <span className="truncate text-[13px] text-indigo-100">Press your shortcut…</span>
            </>
          )}
          <span className="ml-auto shrink-0 pl-2 text-[11px] text-zinc-500">
            {recording ? (pending.length > 0 ? "Now press a key" : "Esc to cancel") : "Click to change"}
          </span>
        </button>
        {!recording && value !== defaultValue ? (
          <Button
            variant="secondary"
            size="lg"
            className="px-3"
            title={`Reset to the default shortcut (${prettyShortcut(defaultValue)})`}
            aria-label={label ? `Reset ${label} to default` : "Reset to default shortcut"}
            onClick={() => {
              setError(null);
              onChange(defaultValue);
            }}
          >
            <Icon name="reset" className="h-4 w-4" />
          </Button>
        ) : null}
      </div>

      {recording ? (
        <p className="text-xs leading-relaxed text-zinc-500">
          Hold <Kbd>Ctrl</Kbd> or <Kbd>Alt</Kbd> and press a key, or press a function key (
          <Kbd>F1</Kbd>–<Kbd>F24</Kbd>) on its own. Press <Kbd>Esc</Kbd> to cancel.
        </p>
      ) : null}

      {error ? (
        <p role="alert" className="text-xs leading-relaxed text-rose-300">
          {error}
        </p>
      ) : null}
    </div>
  );
}
