/**
 * Standardized Sono-Renderer Frontend API Contract (`protocolVersion: 1`).
 *
 * Shared TypeScript contract for both the browser Svelte frontend
 * (`BrowserAdapter` over WASM + Web Worker) and the experimental Svelte desktop
 * frontend (`DesktopAdapter` over wry/tao IPC). No network server or REST API.
 *
 * Authoritative specification: `docs/FRONTEND_API_CONTRACT.md`.
 */

import type { ChartPresentationConfig } from './chart-presentation.ts';
import type { AudioSpeedMode, ExportPhase, HudRenderMode } from './export-types.ts';
import type { ResourceSelection } from './resource-archive.ts';

export const API_PROTOCOL_VERSION = 1 as const;

export type ApiBackendKind = 'cpu' | 'wgpu' | 'webgpu';
export type ExecutionMode = 'interpreter' | 'sono-gcc';
export type PreviewStage = 'intro' | 'gameplay' | 'results';
export type ExportJobId = string;

export type ApiErrorCode =
  | 'unsupported_capability'
  | 'invalid_config'
  | 'invalid_argument'
  | 'not_loaded'
  | 'not_found'
  | 'cancelled'
  | 'io_error'
  | 'render_failed'
  | 'internal_error';

export interface ApiError {
  code: ApiErrorCode;
  message: string;
  recoverable: boolean;
  detail?: Record<string, unknown>;
}

export function createApiError(
  code: ApiErrorCode,
  message: string,
  recoverable = false,
  detail?: Record<string, unknown>
): ApiError {
  return detail ? { code, message, recoverable, detail } : { code, message, recoverable };
}

export function isApiError(value: unknown): value is ApiError {
  if (!value || typeof value !== 'object') return false;
  const candidate = value as Record<string, unknown>;
  return (
    typeof candidate.code === 'string' &&
    typeof candidate.message === 'string' &&
    typeof candidate.recoverable === 'boolean'
  );
}

/** Explicit platform capability matrix advertised by every adapter. */
export interface RendererCapabilities {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  rendererVersion: string;
  platform: 'browser' | 'desktop';
  backends: ApiBackendKind[];
  executionModes: ExecutionMode[];
  hudModes: HudRenderMode[];
  hwMvDecode: boolean;
  hwVideoEncode: boolean;
  directNvenc: boolean;
  filesystemAccess: boolean;
  experimentalVm: boolean;
  additiveParticles: boolean;
  chartPresentation: boolean;
  watermark: boolean;
  maxResolution: { width: number; height: number };
  maxFps: number;
}

export type BooleanCapabilityKey =
  | 'hwMvDecode'
  | 'hwVideoEncode'
  | 'directNvenc'
  | 'filesystemAccess'
  | 'experimentalVm'
  | 'additiveParticles'
  | 'chartPresentation'
  | 'watermark';

export function isCapabilitySupported(
  caps: RendererCapabilities,
  capability: BooleanCapabilityKey
): boolean {
  return caps[capability] === true;
}

/** Browser `File` handle or desktop opaque filesystem path token. */
export type ResourceHandle =
  | { kind: 'file'; file: File }
  | { kind: 'path_token'; token: string; label?: string };

export interface ChartResourceBundle {
  engine: ResourceHandle;
  resources: ResourceHandle;
  level: ResourceHandle;
  skinName?: string;
  /** Per-category choices; absent keeps the engine defaults. Items may come from the bundled Next SEKAI defaults. */
  resourceSelection?: ResourceSelection;
  /** Bundled Next SEKAI files, required when a choice is "Next SEKAI default" (skin: `skin`; others: `defaults` and `engine`). */
  nextSekai?: { skin: ResourceHandle; defaults: ResourceHandle; engine: ResourceHandle };
  music?: ResourceHandle;
  mv?: ResourceHandle;
  background?: ResourceHandle;
  effects?: ResourceHandle;
  particles?: ResourceHandle;
}

export interface ChartLoadResult {
  chartId: string;
  durationSeconds: number;
  title?: string;
  artists?: string;
  author?: string;
  difficulty?: string;
  level?: string;
  warnings: string[];
}

/** The four renderer watermark modes (`WatermarkMode` in `src/watermark.rs`). */
export type WatermarkModeId = 'default' | 'custom_with_default' | 'custom_only' | 'none';

/** Pre-v1.2.0 names, still accepted: `default` and `custom_with_default` respectively. */
export type LegacyWatermarkModeId = 'stationary_bottom_left' | 'moving_background';

export interface WatermarkConfigSummary {
  /** Master switch. `false` turns the watermark off whatever `mode` says. */
  enabled: boolean;
  /** Preferred selector. Omit it to keep the legacy master-switch behavior. */
  mode?: WatermarkModeId | LegacyWatermarkModeId;
  /** Moving custom watermark text (renderer limit: 1..=1024 characters). */
  text?: string;
  /** Fixed attribution opacity, 0..=1. */
  opacity?: number;
  /** Explicit attribution switch, applied after `mode` when both are given. */
  showAttribution?: boolean;
}

/** Shared `RenderConfig` payload compatible with native serde JSON. */
export interface RenderConfigPayload {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  backend: ApiBackendKind;
  executionMode: ExecutionMode;
  width: number;
  height: number;
  fps: number;
  startTime: number;
  duration: number;
  wholeChart: boolean;
  videoCrf: number;
  playbackSpeed: number;
  audioSpeedMode: AudioSpeedMode;
  hudMode: HudRenderMode;
  bgmVolume: number;
  sfxVolume: number;
  mvEnabled: boolean;
  mvBackground: number;
  hwMvDecode: boolean;
  hwVideoEncode: boolean;
  experimentalVmEnabled: boolean;
  additiveParticles?: boolean;
  watermark?: WatermarkConfigSummary;
  presentation?: ChartPresentationConfig;
}

export function validateRenderConfigPayload(config: RenderConfigPayload): string[] {
  const errors: string[] = [];
  if (config.protocolVersion !== API_PROTOCOL_VERSION) {
    errors.push(`unsupported protocolVersion: ${String(config.protocolVersion)}`);
  }
  if (!Number.isInteger(config.width) || config.width < 1 || config.width > 8192) {
    errors.push('width must be an integer in 1..=8192');
  }
  if (!Number.isInteger(config.height) || config.height < 1 || config.height > 8192) {
    errors.push('height must be an integer in 1..=8192');
  }
  if (!Number.isInteger(config.fps) || config.fps < 1 || config.fps > 240) {
    errors.push('fps must be an integer in 1..=240');
  }
  if (!Number.isFinite(config.startTime) || config.startTime < 0) {
    errors.push('startTime must be finite and >= 0');
  }
  if (!Number.isFinite(config.duration) || config.duration <= 0) {
    errors.push('duration must be finite and > 0');
  }
  if (!Number.isInteger(config.videoCrf) || config.videoCrf < 0 || config.videoCrf > 51) {
    errors.push('videoCrf must be an integer in 0..=51');
  }
  if (!Number.isFinite(config.bgmVolume) || config.bgmVolume < 0 || config.bgmVolume > 1) {
    errors.push('bgmVolume must be finite and in 0..=1');
  }
  if (!Number.isFinite(config.sfxVolume) || config.sfxVolume < 0 || config.sfxVolume > 1) {
    errors.push('sfxVolume must be finite and in 0..=1');
  }
  if (!Number.isFinite(config.mvBackground) || config.mvBackground < 0 || config.mvBackground > 100) {
    errors.push('mvBackground must be finite and in 0..=100');
  }
  return errors;
}

export interface RenderProfile {
  id: string;
  name: string;
  updatedAtIso: string;
  config: RenderConfigPayload;
}

export interface PreviewInitOptions {
  width: number;
  height: number;
  stage?: PreviewStage;
  initialTimeSeconds?: number;
}

export interface PreviewState {
  initialized: boolean;
  playing: boolean;
  stage: PreviewStage;
  currentTimeSeconds: number;
  width: number;
  height: number;
}

export interface CapturedFrame {
  width: number;
  height: number;
  timeSeconds: number;
  stage: PreviewStage;
  format: 'rgb24' | 'rgba8';
  bytes: Uint8Array;
}

export interface ExportSubmitRequest {
  output?: ResourceHandle;
  config: RenderConfigPayload;
  jsonEvents?: boolean;
}

export interface ExportStartedEvent {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  event: 'started';
  jobId: ExportJobId;
  width: number;
  height: number;
  fps: number;
}

export interface ExportProgressEvent {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  event: 'progress';
  jobId: ExportJobId;
  phase: ExportPhase;
  completedFrames: number;
  totalFrames: number;
  percentage: number;
  elapsedSeconds: number;
  framesPerSecond: number;
  etaSeconds: number | null;
}

export interface ExportCompletedEvent {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  event: 'completed';
  jobId: ExportJobId;
  submittedFrames: number;
  durationSeconds: number;
  rgbSha1?: string;
  sfxEventSha1?: string;
  outputToken?: string;
}

export interface ExportCancelledEvent {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  event: 'cancelled';
  jobId: ExportJobId;
  completedFrames: number;
}

export interface ExportErrorEvent {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  event: 'error';
  jobId?: ExportJobId;
  error: ApiError;
}

export interface DiagnosticWarningEvent {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  event: 'warning';
  message: string;
  capability?: BooleanCapabilityKey;
}

export interface InterfaceSwitchEvent {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  event: 'interface_switch_requested';
  target: 'egui' | 'svelte_desktop' | 'browser';
}

export type RendererApiEvent =
  | ExportStartedEvent
  | ExportProgressEvent
  | ExportCompletedEvent
  | ExportCancelledEvent
  | ExportErrorEvent
  | DiagnosticWarningEvent
  | InterfaceSwitchEvent;

export interface DiagnosticsSnapshot {
  protocolVersion: typeof API_PROTOCOL_VERSION;
  /** Native renderer crate version; absent from older shells. */
  rendererVersion?: string;
  activeJobs: number;
  warnings: string[];
  lastError: ApiError | null;
  hwAccelerationActive: {
    hwMvDecode: boolean;
    hwVideoEncode: boolean;
  };
}

/**
 * Complete adapter surface implemented by both `BrowserAdapter` and
 * `DesktopAdapter`.
 */
export interface RendererBackendAdapter {
  getCapabilities(): Promise<RendererCapabilities>;
  loadChartResources(bundle: ChartResourceBundle): Promise<ChartLoadResult>;
  previewInit(options: PreviewInitOptions): Promise<PreviewState>;
  previewPlay(): Promise<PreviewState>;
  previewPause(): Promise<PreviewState>;
  previewSeek(timeSeconds: number): Promise<PreviewState>;
  previewResize(width: number, height: number): Promise<PreviewState>;
  setSettings(config: RenderConfigPayload): Promise<void>;
  setWatermark(config: WatermarkConfigSummary): Promise<void>;
  setPresentation(config: ChartPresentationConfig): Promise<void>;
  setPreviewStage(stage: PreviewStage): Promise<PreviewState>;
  captureFrame(): Promise<CapturedFrame>;
  previewDispose(): Promise<void>;
  listProfiles(): Promise<RenderProfile[]>;
  saveProfile(profile: RenderProfile): Promise<RenderProfile>;
  deleteProfile(id: string): Promise<void>;
  submitExport(request: ExportSubmitRequest): Promise<{ jobId: ExportJobId }>;
  cancelExport(jobId: ExportJobId): Promise<{ cancelled: boolean }>;
  getDiagnostics(): Promise<DiagnosticsSnapshot>;
  subscribe(listener: (event: RendererApiEvent) => void): () => void;
}

/** Alias matching `SonoRendererApi` terminology. */
export type SonoRendererApi = RendererBackendAdapter;

export const REQUIRED_API_METHODS = [
  'getCapabilities',
  'loadChartResources',
  'previewInit',
  'previewPlay',
  'previewPause',
  'previewSeek',
  'previewResize',
  'setSettings',
  'setWatermark',
  'setPresentation',
  'setPreviewStage',
  'captureFrame',
  'previewDispose',
  'listProfiles',
  'saveProfile',
  'deleteProfile',
  'submitExport',
  'cancelExport',
  'getDiagnostics',
  'subscribe'
] as const;

export type RequiredApiMethod = (typeof REQUIRED_API_METHODS)[number];

/**
 * Detect missing or non-function adapter methods at startup or in contract tests.
 */
export function findMissingApiMethods(adapter: unknown): RequiredApiMethod[] {
  if (!adapter || typeof adapter !== 'object') {
    return [...REQUIRED_API_METHODS];
  }
  const obj = adapter as Record<string, unknown>;
  return REQUIRED_API_METHODS.filter((method) => typeof obj[method] !== 'function');
}

export function assertCompleteAdapter(adapter: unknown): asserts adapter is RendererBackendAdapter {
  const missing = findMissingApiMethods(adapter);
  if (missing.length > 0) {
    throw createApiError(
      'internal_error',
      `Adapter is missing required methods: ${missing.join(', ')}`,
      false,
      { missingMethods: missing }
    );
  }
}
