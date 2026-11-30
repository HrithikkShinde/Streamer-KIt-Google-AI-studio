import { invoke as tauriInvoke, type InvokeArgs } from "@tauri-apps/api/core";
import {
  listen as tauriListen,
  type EventCallback,
  type UnlistenFn,
} from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getWebSandboxRuntime } from "./webRuntime";

export function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    "__TAURI_INTERNALS__" in window &&
    Boolean((window as unknown as Record<string, unknown>).__TAURI_INTERNALS__)
  );
}

/**
 * True in both native Tauri desktop mode and the live Browser Sandbox runtime.
 */
export function isInteractiveRuntime(): boolean {
  return typeof window !== "undefined";
}

export function safeInvoke<T>(cmd: string, args?: InvokeArgs): Promise<T> {
  if (isTauriRuntime()) {
    return tauriInvoke<T>(cmd, args);
  }
  return getWebSandboxRuntime().invoke<T>(cmd, args);
}

export function safeListen<T>(
  event: string,
  handler: EventCallback<T>
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return tauriListen<T>(event, handler);
  }
  return getWebSandboxRuntime().listen<T>(event, handler);
}

export function startWindowDragging(): Promise<void> {
  if (!isTauriRuntime()) {
    return Promise.resolve();
  }
  return getCurrentWindow().startDragging();
}
