import { useEffect, useState } from "react";

/** `HH:MM:SS` for the recording timer. */
export function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  return [hours, minutes, seconds].map((value) => String(value).padStart(2, "0")).join(":");
}

/** Offset inside the session (`MM:SS`) for a transcript line. */
export function relativeTime(timestamp: string, startedAt: string | null | undefined): string {
  if (!startedAt) return "";
  const line = Date.parse(timestamp);
  const start = Date.parse(startedAt);
  if (!Number.isFinite(line) || !Number.isFinite(start)) return "";
  const total = Math.max(0, Math.floor((line - start) / 1000));
  const minutes = Math.floor(total / 60);
  const seconds = total % 60;
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

const KEY_LABELS: Record<string, string> = {
  SPACE: "Space",
  TAB: "Tab",
  ENTER: "Enter",
  BACKSPACE: "Backspace",
  DELETE: "Delete",
  INSERT: "Insert",
  HOME: "Home",
  END: "End",
  PAGEUP: "Page Up",
  PAGEDOWN: "Page Down",
  ARROWUP: "Up",
  ARROWDOWN: "Down",
  ARROWLEFT: "Left",
  ARROWRIGHT: "Right",
  UP: "Up",
  DOWN: "Down",
  LEFT: "Left",
  RIGHT: "Right",
  ESC: "Esc",
  ESCAPE: "Esc",
  MINUS: "-",
  EQUAL: "=",
  COMMA: ",",
  PERIOD: ".",
  SLASH: "/",
  BACKSLASH: "\\",
  SEMICOLON: ";",
  QUOTE: "'",
  BACKQUOTE: "`",
  BRACKETLEFT: "[",
  BRACKETRIGHT: "]",
  CAPSLOCK: "Caps Lock",
  NUMLOCK: "Num Lock",
  SCROLLLOCK: "Scroll Lock",
  PRINTSCREEN: "Print Screen",
  PAUSE: "Pause",
};

/** Human-friendly shortcut label for copy in the UI (e.g. `Ctrl + Shift + E`). */
export function prettyShortcut(shortcut: string): string {
  const parts = shortcut
    .split("+")
    .map((part) => part.trim())
    .filter(Boolean);
  if (parts.length === 0) return shortcut;
  return parts
    .map((part) => {
      const lower = part.toLowerCase();
      const upper = part.toUpperCase();
      if (["commandorcontrol", "commandorctrl", "cmdorctrl", "cmdorcontrol"].includes(lower)) {
        return "Ctrl";
      }
      if (lower === "control" || lower === "ctrl") return "Ctrl";
      if (lower === "shift") return "Shift";
      if (lower === "alt" || lower === "option") return "Alt";
      if (["super", "cmd", "command", "meta"].includes(lower)) return "Win";
      if (/^KEY[A-Z]$/.test(upper)) return upper.slice(3);
      if (/^DIGIT[0-9]$/.test(upper)) return upper.slice(5);
      if (/^F([1-9]|1[0-9]|2[0-4])$/.test(upper)) return upper;
      if (/^NUMPAD[0-9]$/.test(upper)) return `Num ${upper.slice(6)}`;
      if (["NUMPADADD", "NUMADD", "NUMPADPLUS", "NUMPLUS"].includes(upper)) return "Num +";
      if (["NUMPADSUBTRACT", "NUMSUBTRACT"].includes(upper)) return "Num -";
      if (["NUMPADMULTIPLY", "NUMMULTIPLY"].includes(upper)) return "Num *";
      if (["NUMPADDIVIDE", "NUMDIVIDE"].includes(upper)) return "Num /";
      if (["NUMPADDECIMAL", "NUMDECIMAL"].includes(upper)) return "Num .";
      if (["NUMPADENTER", "NUMENTER"].includes(upper)) return "Num Enter";
      if (["NUMPADEQUAL", "NUMEQUAL"].includes(upper)) return "Num =";
      if (KEY_LABELS[upper]) return KEY_LABELS[upper];
      return part.length === 1 ? part.toUpperCase() : part;
    })
    .join(" + ");
}

/** Re-render periodically while `active` so timers tick without prop drilling. */
export function useNow(active: boolean, intervalMs = 500): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    setNow(Date.now());
    if (!active) return;
    const id = window.setInterval(() => setNow(Date.now()), intervalMs);
    return () => window.clearInterval(id);
  }, [active, intervalMs]);
  return now;
}
