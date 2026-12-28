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
  type ApiErrorCode,
  type CapturedFrame,
  type ChartLoadResult,
  type DiagnosticsSnapshot,
  type ResourceHandle,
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
  type WatermarkConfigSummary,
  type WatermarkModeId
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

/**
 * Wire shape of the native `captureFrame` result (see `captureFrame` in
 * `src/svelte_ui.rs`): raw RGB24 pixels as base64, bounded to 1920x1080.
 */
export interface DesktopCapturedFrameWire {
  width: number;
  height: number;
  timeSeconds: number;
  stage: PreviewStage;
  format: 'rgb24';
  encoding: 'base64';
  bytes: string;
}

const PREVIEW_STAGES: readonly PreviewStage[] = ['intro', 'gameplay', 'results'];

/** Decode and validate a native `captureFrame` result into the shared `CapturedFrame` contract. */
export function decodeCapturedFrameWire(value: unknown): CapturedFrame {
  const malformed = (detail: string) =>
    createApiError('internal_error', `Malformed captureFrame result: ${detail}`, false);
  if (typeof value !== 'object' || value === null) throw malformed('not an object');
  const wire = value as Partial<DesktopCapturedFrameWire>;
  const { width, height, timeSeconds, stage, format, encoding, bytes } = wire;
  if (!Number.isInteger(width) || !Number.isInteger(height) || (width ?? 0) <= 0 || (height ?? 0) <= 0) {
    throw malformed('invalid dimensions');
  }
  if (typeof timeSeconds !== 'number' || !Number.isFinite(timeSeconds) || timeSeconds < 0) {
    throw malformed('invalid timeSeconds');
  }
  if (!PREVIEW_STAGES.includes(stage as PreviewStage)) throw malformed('invalid stage');
  if (format !== 'rgb24' || encoding !== 'base64' || typeof bytes !== 'string') {
    throw malformed('unsupported format or encoding');
  }
  const expected = (width as number) * (height as number) * 3;
  let decoded: Uint8Array;
  try {
    decoded = Uint8Array.from(atob(bytes), (ch) => ch.charCodeAt(0));
  } catch {
    throw malformed('bytes are not valid base64');
  }
  if (decoded.length !== expected) {
    throw malformed(`expected ${expected} RGB bytes, received ${decoded.length}`);
  }
  return {
    width: width as number,
    height: height as number,
    timeSeconds,
    stage: stage as PreviewStage,
    format: 'rgb24',
    bytes: decoded
  };
}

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

/** Native file-dialog purposes understood by the `pickPath` IPC method. */
export type DesktopPickPurpose = 'level' | 'engine' | 'resources' | 'output' | 'replay';

export type DesktopPathHandle = Extract<ResourceHandle, { kind: 'path_token' }>;

/** Result of a native dialog. Only an opaque token crosses IPC; the path stays in Rust. */
export type DesktopPathPick = { cancelled: true } | { cancelled: false; handle: DesktopPathHandle };

/**
 * Chart bundle for the desktop adapter. Engine and resources are optional on
 * desktop (the native resolver falls back to its defaults); only path-token
 * handles can be sent, because browser `File` objects cannot cross IPC.
 */
export interface DesktopChartBundle {
  level: ResourceHandle;
  engine?: ResourceHandle;
  resources?: ResourceHandle;
  skinName?: string;
}

/** Preview-audio outcome reported by `previewPlay`; playback continues when audio is not playing. */
export interface DesktopPreviewAudioStatus {
  state: 'playing' | 'off' | 'unavailable';
  /** Why audio is off or unavailable (for example "this chart has no background music file"). */
  message?: string;
}

/** `previewPlay` result: the preview state plus the background-music preview outcome. */
export type DesktopPreviewPlayState = PreviewState & { audio?: DesktopPreviewAudioStatus };

/**
 * Replay-touch overlay settings for `setReplayTouch`. `replayPath` is a
 * `pickPath('replay')` handle; `null` clears the replay file. Omitted fields
 * keep their native values.
 */
export interface DesktopReplayTouchConfig {
  enabled?: boolean;
  opacity?: number;
  radius?: number;
  thickness?: number;
  replayPath?: DesktopPathHandle | null;
}

/** Request for `acquireChart`. With `fetch: false` only the source is resolved. */
export interface DesktopAcquireChartRequest {
  chartId: string;
  instance?: string;
  fetch: boolean;
}

/**
 * Result of `acquireChart`. Acquired files arrive as path-token handles, so they
 * can be passed to `loadChartResources({ level })` without exposing native paths.
 */
export interface DesktopAcquiredChart {
  chartId: string;
  source: unknown;
  levelInfoUrl: string;
  fetched: boolean;
  paths?: {
    level: DesktopPathHandle;
    bgm?: DesktopPathHandle;
    cover?: DesktopPathHandle;
    infoJson?: DesktopPathHandle;
  };
  metadataOverrides?: unknown;
  /** Notes to show the user, such as a preview clip used in place of the full music. */
  warnings?: string[];
}

/** Watermark state the shell shows: the shared mode and the moving text (empty for image content). */
export interface DesktopWatermarkState {
  mode: WatermarkModeId;
  text: string;
}

const WATERMARK_MODE_VALUES: readonly WatermarkModeId[] = ['default', 'custom_with_default', 'custom_only', 'none'];

/**
 * Read the watermark state from the native `getSettings` payload. The mode comes from the
 * native `WatermarkConfig::mode` mapping (`watermark.mode`), so the shell never re-derives it.
 */
export function parseDesktopWatermarkState(settings: unknown): DesktopWatermarkState {
  const watermark = (settings as { watermark?: { mode?: unknown; moving?: { content?: { text?: unknown } } } } | null)?.watermark;
  if (!watermark || typeof watermark.mode !== 'string' || !WATERMARK_MODE_VALUES.includes(watermark.mode as WatermarkModeId)) {
    throw createApiError('internal_error', 'Native settings did not report a watermark mode.', false);
  }
  const text = watermark.moving?.content?.text;
  return { mode: watermark.mode as WatermarkModeId, text: typeof text === 'string' ? text : '' };
}

/** Renderer limit for moving watermark text (`setWatermark`, 1..=1024 characters). */
export const DESKTOP_WATERMARK_TEXT_MAX_LENGTH = 1024;

/** The first problem with moving watermark text, or `null` when the native renderer accepts it. */
export function desktopWatermarkTextProblem(text: string): string | null {
  const trimmed = text.trim();
  if (trimmed.length === 0) return 'The moving watermark needs text.';
  if (trimmed.length > DESKTOP_WATERMARK_TEXT_MAX_LENGTH) {
    return `Moving watermark text is limited to ${DESKTOP_WATERMARK_TEXT_MAX_LENGTH} characters.`;
  }
  if (/[\r\n]/.test(trimmed)) return 'Moving watermark text must be a single line.';
  return null;
}

export interface DesktopRendererAdapter extends Omit<RendererBackendAdapter, 'previewPlay'> {
  /** Reads the current watermark mode and moving text from the native configuration. */
  getWatermarkState(): Promise<DesktopWatermarkState>;
  /** Returns the shared preview state plus the background-music preview outcome. */
  previewPlay(): Promise<DesktopPreviewPlayState>;
  loadChartResources(bundle: DesktopChartBundle): Promise<ChartLoadResult>;
  acquireChart(request: DesktopAcquireChartRequest): Promise<DesktopAcquiredChart>;
  submitExport(request: ExportSubmitRequest): Promise<{ jobId: ExportJobId }>;
  pickPath(purpose: DesktopPickPurpose): Promise<DesktopPathPick>;
  setReplayTouch(config: DesktopReplayTouchConfig): Promise<void>;
  setPreviewAudio(enabled: boolean): Promise<void>;
  applyProfile(id: string): Promise<void>;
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

/**
 * Validate a handle before it crosses IPC. `File` handles are rejected with an
 * explicit capability error instead of being serialized as `{}`.
 */
export function requirePathHandle(
  handle: ResourceHandle | undefined,
  field: string,
  required: boolean
): DesktopPathHandle | undefined {
  if (handle === undefined) {
    if (required) {
      throw createApiError('invalid_argument', `${field} path handle is required`, true, { field });
    }
    return undefined;
  }
  if (handle.kind !== 'path_token') {
    throw createApiError(
      'unsupported_capability',
      `${field}: browser File handles cannot cross desktop IPC; choose it with pickPath`,
      true,
      { field }
    );
  }
  if (typeof handle.token !== 'string' || handle.token.trim() === '') {
    throw createApiError('invalid_argument', `${field} path token must be a non-empty string`, true, { field });
  }
  return { kind: 'path_token', token: handle.token };
}

/**
 * Decode a native profile summary. Native profiles store the full native
 * configuration; the WebView receives it with every path redacted and reads
 * only the identity fields, so the config is typed loosely here.
 */
function decodeProfileWire(value: unknown): RenderProfile {
  const malformed = () => createApiError('internal_error', 'Malformed profile result', false);
  if (typeof value !== 'object' || value === null) throw malformed();
  const wire = value as { id?: unknown; name?: unknown; updatedUnixTimeMs?: unknown; config?: unknown };
  if (typeof wire.id !== 'string' || typeof wire.name !== 'string') throw malformed();
  const updatedMs = Number(wire.updatedUnixTimeMs);
  const updatedAtIso = Number.isFinite(updatedMs) && updatedMs > 0 ? new Date(updatedMs).toISOString() : '';
  return {
    id: wire.id,
    name: wire.name,
    updatedAtIso,
    config: (wire.config ?? {}) as RenderConfigPayload
  };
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
type AcquisitionOutcome = { kind: 'ok'; result: unknown } | { kind: 'error'; error: ApiError };

/** acquisitionId from an `acquireChart` response that started a download, if any. */
function acquisitionIdOf(value: unknown): string | undefined {
  if (value && typeof value === 'object') {
    const id = (value as { acquisitionId?: unknown }).acquisitionId;
    if (typeof id === 'string' && id !== '') return id;
  }
  return undefined;
}

/** Decode an `acquireChart` event envelope payload into its acquisition outcome. */
function acquisitionEventOf(event: unknown): { id: string; outcome: AcquisitionOutcome } | undefined {
  if (!event || typeof event !== 'object') return undefined;
  const e = event as Record<string, unknown>;
  if (e.event !== 'acquireChart' || typeof e.acquisitionId !== 'string') return undefined;
  if (e.ok === true) return { id: e.acquisitionId, outcome: { kind: 'ok', result: e.result } };
  const err = (e.error ?? {}) as { code?: unknown; message?: unknown; recoverable?: unknown };
  const code = (typeof err.code === 'string' ? err.code : 'internal_error') as ApiErrorCode;
  const message = typeof err.message === 'string' ? err.message : 'chart acquisition failed';
  return {
    id: e.acquisitionId,
    outcome: { kind: 'error', error: createApiError(code, message, err.recoverable === true) }
  };
}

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

  /** Fetching acquisitions awaiting their `acquireChart` event, keyed by acquisitionId. */
  const pendingAcquisitions = new Map<string, (outcome: AcquisitionOutcome) => void>();
  /** Outcomes that arrived before their `acquireChart` response was processed. */
  const earlyAcquisitions = new Map<string, AcquisitionOutcome>();

  const settleAcquisition = async (outcome: AcquisitionOutcome): Promise<DesktopAcquiredChart> => {
    if (outcome.kind === 'error') throw outcome.error;
    const raw = outcome.result as (DesktopAcquiredChart & { paths?: Record<string, unknown> }) | undefined;
    if (!raw || typeof raw !== 'object' || typeof raw.chartId !== 'string' || typeof raw.fetched !== 'boolean') {
      throw createApiError('internal_error', 'acquireChart returned a malformed result', true);
    }
    if (raw.paths === undefined) return raw as DesktopAcquiredChart;
    const paths: NonNullable<DesktopAcquiredChart['paths']> = {
      level: requirePathHandle(raw.paths.level as DesktopPathHandle | undefined, 'paths.level', true) as DesktopPathHandle
    };
    for (const key of ['bgm', 'cover', 'infoJson'] as const) {
      const handle = raw.paths[key] as DesktopPathHandle | undefined;
      if (handle !== undefined) paths[key] = requirePathHandle(handle, `paths.${key}`, true) as DesktopPathHandle;
    }
    return { ...raw, paths } as DesktopAcquiredChart;
  };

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
      const acquisition = acquisitionEventOf(msg.event);
      if (acquisition) {
        const waiter = pendingAcquisitions.get(acquisition.id);
        if (waiter) {
          pendingAcquisitions.delete(acquisition.id);
          waiter(acquisition.outcome);
        } else {
          earlyAcquisitions.set(acquisition.id, acquisition.outcome);
        }
        return;
      }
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
    async loadChartResources(bundle: DesktopChartBundle) {
      const payload = {
        level: requirePathHandle(bundle.level, 'level', true),
        engine: requirePathHandle(bundle.engine, 'engine', false),
        resources: requirePathHandle(bundle.resources, 'resources', false),
        skinName: bundle.skinName
      };
      return call<ChartLoadResult>('loadChartResources', payload);
    },
    async acquireChart(request: DesktopAcquireChartRequest) {
      const chartId = typeof request.chartId === 'string' ? request.chartId.trim() : '';
      if (chartId === '') {
        throw createApiError('invalid_argument', 'chartId must not be empty', true, { field: 'chartId' });
      }
      const params: Record<string, unknown> = { chartId, fetch: request.fetch === true };
      if (request.instance !== undefined) params.instance = request.instance;
      const started = await call<unknown>('acquireChart', params);
      const acquisitionId = acquisitionIdOf(started);
      if (acquisitionId === undefined) {
        // Non-fetch: the outcome is returned directly.
        return settleAcquisition({ kind: 'ok', result: started });
      }
      // Download: the outcome arrives as an `acquireChart` event; the UI never blocks on it.
      const early = earlyAcquisitions.get(acquisitionId);
      if (early) {
        earlyAcquisitions.delete(acquisitionId);
        return settleAcquisition(early);
      }
      return new Promise<DesktopAcquiredChart>((resolve, reject) => {
        pendingAcquisitions.set(acquisitionId, (outcome) => {
          settleAcquisition(outcome).then(resolve, reject);
        });
      });
    },
    async pickPath(purpose: DesktopPickPurpose) {
      const result = await call<{ cancelled?: unknown; token?: unknown; label?: unknown }>('pickPath', { purpose });
      if (result.cancelled === true) return { cancelled: true } as const;
      if (typeof result.token !== 'string' || result.token === '') {
        throw createApiError('internal_error', 'pickPath returned no path token', true);
      }
      const label = typeof result.label === 'string' ? result.label : undefined;
      return { cancelled: false, handle: { kind: 'path_token', token: result.token, label } } as const;
    },
    async setReplayTouch(config: DesktopReplayTouchConfig) {
      const { replayPath, ...rest } = config;
      const payload: Record<string, unknown> = { ...rest };
      if (replayPath === null) {
        payload.replayPath = null;
      } else if (replayPath !== undefined) {
        payload.replayPath = requirePathHandle(replayPath, 'replayPath', true);
      }
      await call<void>('setReplayTouch', payload);
    },
    async applyProfile(id: string) {
      if (typeof id !== 'string' || id.trim() === '') {
        throw createApiError('invalid_argument', 'profile id must not be empty', true);
      }
      await call<void>('applyProfile', { id });
    },
    async previewInit(opts: PreviewInitOptions) {
      return call<PreviewState>('previewInit', opts);
    },
    async setPreviewAudio(enabled: boolean) {
      if (typeof enabled !== 'boolean') {
        throw createApiError('invalid_argument', 'enabled must be a boolean', true);
      }
      await call<{ enabled: boolean }>('setPreviewAudio', { enabled });
    },
    async previewPlay() {
      return call<DesktopPreviewPlayState>('previewPlay');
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
    async getWatermarkState() {
      return parseDesktopWatermarkState(await call<unknown>('getSettings'));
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
      return decodeCapturedFrameWire(await call<unknown>('captureFrame'));
    },
    async previewDispose() {
      await call<void>('previewDispose');
    },
    async listProfiles() {
      const items = await call<unknown>('listProfiles');
      if (!Array.isArray(items)) {
        throw createApiError('internal_error', 'listProfiles must return an array', false);
      }
      return items.map(decodeProfileWire);
    },
    async saveProfile(profile: RenderProfile) {
      // Native profiles capture the active native configuration; the shell
      // sends only the name so no WebView-held configuration reaches the store.
      return decodeProfileWire(await call<unknown>('saveProfile', { name: profile.name }));
    },
    async deleteProfile(id: string) {
      await call<void>('deleteProfile', { id });
    },
    async submitExport(request: ExportSubmitRequest) {
      const errors = validateRenderConfigPayload(request.config);
      if (errors.length > 0) {
        throw createApiError('invalid_config', errors.join('; '), true, { errors });
      }
      const output = requirePathHandle(request.output, 'output', true);
      return call<{ jobId: ExportJobId }>('submitExport', {
        output,
        config: request.config,
        jsonEvents: request.jsonEvents
      });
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
