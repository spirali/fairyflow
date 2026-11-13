/**
 * How often the editor checks its connection, and after how long without any message from the
 * server it counts as lost (feature 015, FR-027, R-15). Tests set `window.__ff2Heartbeat` before
 * the app loads to use shorter values.
 */
declare global {
  interface Window {
    __ff2Heartbeat?: { intervalMs?: number; timeoutMs?: number };
  }
}

export const HEARTBEAT_INTERVAL_MS = 5000;
export const HEARTBEAT_TIMEOUT_MS = 12000;

export function heartbeat(): { intervalMs: number; timeoutMs: number } {
  const override = typeof window === "undefined" ? undefined : window.__ff2Heartbeat;
  return {
    intervalMs: override?.intervalMs ?? HEARTBEAT_INTERVAL_MS,
    timeoutMs: override?.timeoutMs ?? HEARTBEAT_TIMEOUT_MS,
  };
}
