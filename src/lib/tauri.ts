import { getCurrentWindow } from "@tauri-apps/api/window";

export type WindowLabel = "control" | "overlay";

/** Which of the two Tauri webviews this document is running inside. */
export function windowLabel(): WindowLabel {
  try {
    return getCurrentWindow().label === "overlay" ? "overlay" : "control";
  } catch {
    // Only reachable when the page is opened in a plain browser during development.
    return new URLSearchParams(window.location.search).get("window") === "overlay"
      ? "overlay"
      : "control";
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
