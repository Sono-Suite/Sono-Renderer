/**
 * Experimental Desktop Svelte IPC Adapter (`protocolVersion: 1`).
 *
 * Implements the exact same `RendererBackendAdapter` contract as
 * `BrowserAdapter`, backed by a strict, validated Wry IPC bridge
 * (`window.ipc.postMessage` + reply handler).
 *
 * Security: restricts IPC transport to trusted bundled origins
 * (`sono:`, `http://sono.localhost`, `https://sono.localhost`, or a caller
 * allowlist) and rejects malformed/unexpected envelopes with typed `ApiError`.
 */

import {
  API_PROTOCOL_VERSION,
  createApiError,
  isApiError,
  validateRenderConfigPayload,
  type ApiError,
  type CapturedFrame,
  type ChartLoadResult,
  type ChartResourceBundle,
  type DiagnosticsSnapshot,
  type ExportJobId,
  type ExportSubmitRequest,
  type PreviewInitOptions,
  type PreviewStage,
  type PreviewState,
  type RenderConfigPayload,
  type RenderProfile,
  type RendererApiEvent,
  type RendererBackendAdapter,
  type RendererCapabilities,
  type WatermarkConfigSummary
} from './api-contract.ts';
import type { ChartPresentationConfig } from './chart-presentation.ts';

export const TRUSTED_DESKTOP_ORIGINS = [
  'sono:',
  'http://sono.localhost',
  'https://sono.localhost'
] as const;

export const DEFAULT_DESKTOP_IPC_TIMEOUT_MS = 30_000;

export interface DesktopIpcRequest {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  kind: 'request';
  id: number;
  method: string;
  params?: unknown;
}

export type DesktopIpcResponse =
  | {
      protocolVersion: typeof API_PROTOCOL_VERSION;
      kind: 'response';
      id: number;
      ok: true;
      result: unknown;
    }
  | {
      protocolVersion: typeof API_PROTOCOL_VERSION;
      kind: 'response';
      id: number;
      ok: false;
      error: ApiError;
    };

export interface DesktopIpcEventMessage {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  kind: 'event';
  event: RendererApiEvent;
}

export type DesktopIpcIncoming = DesktopIpcResponse | DesktopIpcEventMessage;

export interface DesktopIpcTransport {
  readonly origin: string;
  postMessage(raw: string): void;
}

export interface DesktopAdapterOptions {
  allowedOrigins?: readonly string[];
  timeoutMs?: number;
}

export type DesktopInterfaceTarget = 'native' | 'svelte';

export interface DesktopRendererAdapter extends RendererBackendAdapter {
  requestInterfaceSwitch(target: DesktopInterfaceTarget): Promise<void>;
  restartApplication(): Promise<void>;
  handleIncomingMessage(raw: string): void;
  dispose(): void;
}

/**
 * Check whether an IPC transport origin matches the trusted bundled-origin
 * allowlist (`sono:`, `http://sono.localhost`, `https://sono.localhost`, etc.).
 */
export function isTrustedDesktopOrigin(
  origin: string,
  allowedOrigins: readonly string[] = TRUSTED_DESKTOP_ORIGINS
): boolean {
  const trimmed = origin.trim().toLowerCase();
  if (!trimmed) return false;
  for (const allowed of allowedOrigins) {
    const normalized = allowed.trim().toLowerCase();
    if (!normalized) continue;
    if (normalized.endsWith(':')) {
      if (trimmed === normalized || trimmed.startsWith(`${normalized}//`)) {
        return true;
      }
    } else if (trimmed === normalized) {
      return true;
    }
  }
  return false;
}

/**
 * Parse and strictly validate an incoming JSON IPC message from the native host.
 * Throws a typed `ApiError` on malformed JSON, wrong `protocolVersion`, or
 * invalid envelope fields.
 */
export function parseDesktopIpcMessage(raw: string): DesktopIpcIncoming {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    throw createApiError('internal_error', 'Malformed JSON received over desktop IPC', false);
  }
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    throw createApiError('internal_error', 'Desktop IPC envelope must be a JSON object', false);
  }
  const obj = parsed as Record<string, unknown>;
  if (obj.protocolVersion !== API_PROTOCOL_VERSION) {
    throw createApiError(
      'internal_error',
      `Unsupported desktop IPC protocolVersion: ${String(obj.protocolVersion)}`,
      false
    );
  }
  if (obj.kind === 'response') {
    if (typeof obj.id !== 'number' || !Number.isInteger(obj.id) || obj.id <= 0) {
      throw createApiError('internal_error', 'Desktop IPC response id must be a positive integer', false);
    }
    if (obj.ok === true) {
      return {
        protocolVersion: API_PROTOCOL_VERSION,
        kind: 'response',
        id: obj.id,
        ok: true,
        result: obj.result
      };
    }
    if (obj.ok === false) {
      if (!isApiError(obj.error)) {
        throw createApiError(
          'internal_error',
          'Desktop IPC error response is missing a valid ApiError payload',
          false
        );
      }
      return {
        protocolVersion: API_PROTOCOL_VERSION,
        kind: 'response',
        id: obj.id,
        ok: false,
        error: obj.error
      };
    }
    throw createApiError('internal_error', 'Desktop IPC response must include boolean ok', false);
  }
  if (obj.kind === 'event') {
    const event = obj.event as Record<string, unknown> | undefined;
    if (
      !event ||
      typeof event !== 'object' ||
      event.protocolVersion !== API_PROTOCOL_VERSION ||
      typeof event.event !== 'string'
    ) {
      throw createApiError('internal_error', 'Desktop IPC event envelope is invalid', false);
    }
    return {
      protocolVersion: API_PROTOCOL_VERSION,
      kind: 'event',
      event: obj.event as RendererApiEvent
    };
  }
  throw createApiError('internal_error', `Unknown desktop IPC message kind: ${String(obj.kind)}`, false);
}

interface PendingCall {
  resolve: (value: unknown) => void;
  reject: (error: ApiError) => void;
  timer: ReturnType<typeof setTimeout>;
}

/**
 * Create a validated `DesktopRendererAdapter` speaking JSON-RPC-like envelopes
 * over a Wry IPC transport.
 */
export function createDesktopRendererAdapter(
  transport: DesktopIpcTransport,
  options: DesktopAdapterOptions = {}
): DesktopRendererAdapter {
  const allowedOrigins = options.allowedOrigins ?? TRUSTED_DESKTOP_ORIGINS;
  if (!isTrustedDesktopOrigin(transport.origin, allowedOrigins)) {
    throw createApiError(
      'unsupported_capability',
      `Untrusted desktop IPC origin: ${transport.origin}`,
      false,
      { origin: transport.origin }
    );
  }

  const timeoutMs = Math.max(1, options.timeoutMs ?? DEFAULT_DESKTOP_IPC_TIMEOUT_MS);
  let nextId = 1;
  let disposed = false;
  const pending = new Map<number, PendingCall>();
  const listeners = new Set<(event: RendererApiEvent) => void>();

  const emitEvent = (event: RendererApiEvent) => {
    for (const listener of listeners) {
      listener(event);
    }
  };

  const call = <T>(method: string, params?: unknown): Promise<T> => {
    if (disposed) {
      return Promise.reject(createApiError('not_loaded', 'Desktop IPC adapter has been disposed', false));
    }
    const id = nextId++;
    const envelope: DesktopIpcRequest =
      params === undefined
        ? { protocolVersion: API_PROTOCOL_VERSION, kind: 'request', id, method }
        : { protocolVersion: API_PROTOCOL_VERSION, kind: 'request', id, method, params };

    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(
          createApiError(
            'internal_error',
            `Desktop IPC request "${method}" (id=${id}) timed out after ${timeoutMs}ms`,
            true,
            { method, id, timeoutMs }
          )
        );
      }, timeoutMs);

      pending.set(id, {
        resolve: resolve as (value: unknown) => void,
        reject,
        timer
      });

      try {
        transport.postMessage(JSON.stringify(envelope));
      } catch (err) {
        clearTimeout(timer);
        pending.delete(id);
        reject(
          createApiError(
            'internal_error',
            `Desktop IPC transport failed to send "${method}": ${String(err)}`,
            true
          )
        );
      }
    });
  };

  const handleIncomingMessage = (raw: string): void => {
    let msg: DesktopIpcIncoming;
    try {
      msg = parseDesktopIpcMessage(raw);
    } catch (err) {
      const apiErr = isApiError(err)
        ? err
        : createApiError('internal_error', String(err), false);
      emitEvent({
        protocolVersion: API_PROTOCOL_VERSION,
        event: 'error',
        error: apiErr
      });
      return;
    }

    if (msg.kind === 'event') {
      emitEvent(msg.event);
      return;
    }

    const entry = pending.get(msg.id);
    if (!entry) {
      emitEvent({
        protocolVersion: API_PROTOCOL_VERSION,
        event: 'error',
        error: createApiError(
          'internal_error',
          `Unexpected desktop IPC response for unknown request id=${msg.id}`,
          false
        )
      });
      return;
    }
    clearTimeout(entry.timer);
    pending.delete(msg.id);
    if (msg.ok) {
      entry.resolve(msg.result);
    } else {
      entry.reject(msg.error);
    }
  };

  return {
    async getCapabilities() {
      return call<RendererCapabilities>('getCapabilities');
    },
    async loadChartResources(bundle: ChartResourceBundle) {
      return call<ChartLoadResult>('loadChartResources', bundle);
    },
    async previewInit(opts: PreviewInitOptions) {
      return call<PreviewState>('previewInit', opts);
    },
    async previewPlay() {
      return call<PreviewState>('previewPlay');
    },
    async previewPause() {
      return call<PreviewState>('previewPause');
    },
    async previewSeek(timeSeconds: number) {
      if (!Number.isFinite(timeSeconds) || timeSeconds < 0) {
        throw createApiError('invalid_argument', 'seek time must be finite and >= 0', true);
      }
      return call<PreviewState>('previewSeek', { timeSeconds });
    },
    async previewResize(width: number, height: number) {
      return call<PreviewState>('previewResize', { width, height });
    },
    async setSettings(config: RenderConfigPayload) {
      const errors = validateRenderConfigPayload(config);
      if (errors.length > 0) {
        throw createApiError('invalid_config', errors.join('; '), true, { errors });
      }
      await call<void>('setSettings', config);
    },
    async setWatermark(config: WatermarkConfigSummary) {
      await call<void>('setWatermark', config);
    },
    async setPresentation(config: ChartPresentationConfig) {
      await call<void>('setPresentation', config);
    },
    async setPreviewStage(stage: PreviewStage) {
      return call<PreviewState>('setPreviewStage', { stage });
    },
    async captureFrame() {
      return call<CapturedFrame>('captureFrame');
    },
    async previewDispose() {
      await call<void>('previewDispose');
    },
    async listProfiles() {
      return call<RenderProfile[]>('listProfiles');
    },
    async saveProfile(profile: RenderProfile) {
      const errors = validateRenderConfigPayload(profile.config);
      if (errors.length > 0) {
        throw createApiError('invalid_config', errors.join('; '), true, { errors });
      }
      return call<RenderProfile>('saveProfile', profile);
    },
    async deleteProfile(id: string) {
      await call<void>('deleteProfile', { id });
    },
    async submitExport(request: ExportSubmitRequest) {
      const errors = validateRenderConfigPayload(request.config);
      if (errors.length > 0) {
        throw createApiError('invalid_config', errors.join('; '), true, { errors });
      }
      return call<{ jobId: ExportJobId }>('submitExport', request);
    },
    async cancelExport(jobId: ExportJobId) {
      return call<{ cancelled: boolean }>('cancelExport', { jobId });
    },
    async getDiagnostics() {
      return call<DiagnosticsSnapshot>('getDiagnostics');
    },
    subscribe(listener: (event: RendererApiEvent) => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    async requestInterfaceSwitch(target: DesktopInterfaceTarget) {
      await call<void>('requestInterfaceSwitch', { target });
    },
    async restartApplication() {
      await call<void>('restartApplication');
    },
    handleIncomingMessage,
    dispose() {
      if (disposed) return;
      disposed = true;
      for (const entry of pending.values()) {
        clearTimeout(entry.timer);
        entry.reject(createApiError('cancelled', 'Desktop IPC adapter disposed', false));
      }
      pending.clear();
      listeners.clear();
    }
  };
}
