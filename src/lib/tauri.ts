import { getCurrentWindow } from "@tauri-apps/api/window";

export type WindowLabel = "control" | "overlay" | "screen-overlay";

/** Which of the three Tauri webviews this document is running inside. */
export function windowLabel(): WindowLabel {
  try {
    const label = getCurrentWindow().label;
    if (label === "overlay" || label === "screen-overlay") return label;
    return "control";
  } catch {
    // Only reachable when the page is opened in a plain browser during development.
    const param = new URLSearchParams(window.location.search).get("window");
    if (param === "overlay") return "overlay";
    if (param === "screen") return "screen-overlay";
    return "control";
  }
}

/** Tauri rejects with plain strings, JS errors, or occasionally objects. */
export function errorMessage(err: unknown): string {
  if (typeof err === "string" && err.trim()) return err;
  if (err instanceof Error && err.message) return err.message;
  if (err && typeof err === "object" && "message" in err) {
    const message = (err as { message: unknown }).message;
    if (typeof message === "string" && message.trim()) return message;
  }
  return "Something went wrong. Please try again.";
}
