import { invoke as tauriInvoke, type InvokeArgs } from "@tauri-apps/api/core";
import {
  listen as tauriListen,
  type EventCallback,
  type UnlistenFn,
} from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

const DESKTOP_REQUIRED_MSG =
  "Requires the Streamer Kit Windows desktop runtime (Tauri backend unavailable in browser preview).";

export function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    "__TAURI_INTERNALS__" in window &&
    Boolean((window as unknown as Record<string, unknown>).__TAURI_INTERNALS__)
  );
}

export function safeInvoke<T>(cmd: string, args?: InvokeArgs): Promise<T> {
  if (!isTauriRuntime()) {
    return Promise.reject(new Error(DESKTOP_REQUIRED_MSG));
  }
  return tauriInvoke<T>(cmd, args);
}

export function safeListen<T>(
  event: string,
  handler: EventCallback<T>
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return Promise.resolve(() => {});
  }
  return tauriListen<T>(event, handler);
}

export function startWindowDragging(): Promise<void> {
  if (!isTauriRuntime()) {
    return Promise.resolve();
  }
  return getCurrentWindow().startDragging();
}
