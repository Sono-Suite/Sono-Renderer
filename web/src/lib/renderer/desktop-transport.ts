/**
 * Wry WebView transport for the experimental desktop Svelte shell.
 *
 * Outbound: `window.ipc.postMessage(raw)` (Wry's IPC bridge).
 * Inbound: the native host calls `window.__sonoIpcReceive(raw)` with the JSON
 * envelope as a string literal (see `launch()` in `src/svelte_ui.rs`).
 *
 * The transport does not decide trust on its own: `createDesktopRendererAdapter`
 * validates the origin reported here against `TRUSTED_DESKTOP_ORIGINS`, and the
 * native handler rejects requests from any other origin.
 */

import type { DesktopIpcTransport } from './desktop-adapter.ts';

export interface DesktopIpcScope {
  ipc?: { postMessage?: (raw: string) => void };
  location?: { href: string };
  __sonoIpcReceive?: (message: unknown) => void;
}

/** True when running inside the native Wry shell (`window.ipc` is available). */
export function isDesktopShellScope(scope: unknown): boolean {
  if (typeof scope !== 'object' || scope === null) return false;
  const ipc = (scope as DesktopIpcScope).ipc;
  return typeof ipc === 'object' && ipc !== null && typeof ipc.postMessage === 'function';
}

/**
 * Derive the origin string that the trusted-origin check expects from the page URL.
 * Custom-protocol pages (`sono://localhost/...`) report `null` as `origin`, so the
 * scheme and host are taken from the href instead.
 */
export function desktopOriginFromHref(href: string): string {
  const trimmed = href.trim();
  if (/^sono:\/\//i.test(trimmed)) return 'sono://localhost';
  try {
    const url = new URL(trimmed);
    if (url.protocol === 'http:' || url.protocol === 'https:') return url.origin;
  } catch {
    // Fall through to an empty origin, which the adapter rejects as untrusted.
  }
  return '';
}

export interface DesktopWryTransport {
  transport: DesktopIpcTransport;
  /** Register `onMessage` as the inbound handler; returns a detach function. */
  attach(onMessage: (raw: string) => void): () => void;
}

/**
 * Build a Wry transport over `scope`. Throws a plain Error when the native IPC
 * bridge is missing so callers can show the desktop-unavailable state.
 */
export function createWryDesktopTransport(scope: DesktopIpcScope): DesktopWryTransport {
  if (!isDesktopShellScope(scope)) {
    throw new Error('Native IPC bridge (window.ipc.postMessage) is not available');
  }
  const origin = desktopOriginFromHref(scope.location?.href ?? '');
  const transport: DesktopIpcTransport = {
    origin,
    postMessage(raw: string) {
      (scope.ipc as { postMessage: (raw: string) => void }).postMessage(raw);
    }
  };
  return {
    transport,
    attach(onMessage: (raw: string) => void) {
      const receive = (message: unknown) => {
        // The native host passes a string literal; accept an object defensively.
        const raw = typeof message === 'string' ? message : JSON.stringify(message);
        if (raw === undefined) return;
        onMessage(raw);
      };
      scope.__sonoIpcReceive = receive;
      return () => {
        if (scope.__sonoIpcReceive === receive) {
          delete scope.__sonoIpcReceive;
        }
      };
    }
  };
}
