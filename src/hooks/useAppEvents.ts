import { useEffect } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import * as api from "../api";
import { errorMessage } from "../lib/tauri";
import { useAppStore } from "../store";
import type {
  AppConfig,
  ErrorPayload,
  FinalTranscriptPayload,
  InteractivePayload,
  LevelPayload,
  NotesCompletePayload,
  OcrResultPayload,
  OverlayModePayload,
  QaCompletePayload,
  QaStartedPayload,
  SessionStartedPayload,
  SessionStoppedPayload,
  SessionStatus,
  TextPayload,
} from "../types";

/**
 * Subscribe both webviews to the backend's event stream and hydrate the initial
 * state once every listener is in place.
 */
export function useAppEvents(): void {
  useEffect(() => {
    let disposed = false;
    const unlisteners: UnlistenFn[] = [];
    const store = () => useAppStore.getState();

    const register = async <T,>(event: string, handler: (payload: T) => void) => {
      const unlisten = await listen<T>(event, (message) => {
        if (!disposed) handler(message.payload);
      });
      if (disposed) {
        unlisten();
      } else {
        unlisteners.push(unlisten);
      }
    };

    void (async () => {
      try {
        await Promise.all([
          register<SessionStatus>("status:changed", (payload) => store().applyStatus(payload)),
          register<SessionStartedPayload>("session:started", (payload) =>
            store().applySessionStarted(payload.id, payload.startedAt),
          ),
          register<SessionStoppedPayload>("session:stopped", (payload) =>
            store().applySessionStopped(payload),
          ),
          register<TextPayload>("transcript:partial", (payload) =>
            store().applyPartial(payload.text),
          ),
          register<FinalTranscriptPayload>("transcript:final", (payload) =>
            store().applyFinal({ text: payload.text, timestamp: payload.timestamp }),
          ),
          register<TextPayload>("notes:started", () => store().applyNotesStarted()),
          register<TextPayload>("notes:chunk", (payload) => store().applyNotesChunk(payload.text)),
          register<NotesCompletePayload>("notes:complete", (payload) => {
            store().applyNotesComplete(payload.notes, payload.error);
            if (payload.error) store().pushToast("error", payload.error);
          }),
          register<LevelPayload>("audio:level", (payload) => store().applyLevel(payload.level)),
          register<AppConfig>("config:updated", (payload) => store().applyConfig(payload)),
          register<InteractivePayload>("overlay:interactive", (payload) =>
            store().applyInteractive(payload.interactive),
          ),
          register<ErrorPayload>("error", (payload) => store().pushToast("error", payload.message)),
          register<OverlayModePayload>("overlay:mode", (payload) =>
            store().applyOverlayMode(payload.mode),
          ),
          register<OcrResultPayload>("ocr:result", (payload) => store().applyOcrResult(payload)),
          register<QaStartedPayload>("qa:started", (payload) =>
            store().applyQaStarted(payload.pageCount, payload.coding),
          ),
          register<TextPayload>("qa:chunk", (payload) => store().applyQaChunk(payload.text)),
          register<QaCompletePayload>("qa:complete", (payload) => {
            store().applyQaComplete(payload);
            if (payload.error) store().pushToast("error", payload.error);
          }),
        ]);

        if (disposed) return;
        try {
          const [config, status, snapshot, interactive, overlayMode, screen, ocrText] =
            await Promise.all([
              api.getConfig(),
              api.getStatus(),
              api.getCurrentSession(),
              api.getOverlayInteractive(),
              api.getOverlayMode(),
              api.getScreenState(),
              api.getOcrText(),
            ]);
          if (!disposed) {
            store().hydrate({
              config,
              status,
              snapshot,
              interactive,
              overlayMode,
              screen,
              ocrText,
            });
          }
        } catch (err) {
          if (!disposed) {
            store().finishHydration(errorMessage(err));
            store().pushToast("error", errorMessage(err));
          }
        }
      } catch (err) {
        if (!disposed) {
          store().finishHydration(errorMessage(err));
          store().pushToast("error", errorMessage(err));
        }
      }
    })();

    return () => {
      disposed = true;
      for (const unlisten of unlisteners) unlisten();
    };
  }, []);
}
