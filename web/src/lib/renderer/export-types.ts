import type { ExportStageRecord } from './export-stage-record';
import type { WatchdogRecord } from './export-watchdog';
import type { ResourceSelection } from './resource-archive.ts';
import type { PjsekaiBackgroundVersion } from './pjsekai-background.ts';

export const MIN_PLAYBACK_SPEED = 1 / 128;
export const MAX_PLAYBACK_SPEED = 128;
export const DEFAULT_PLAYBACK_SPEED = 1;
export const PLAYBACK_SPEED_PRESETS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 2] as const;
export type AudioSpeedMode = 'preserve-pitch' | 'pitch-shift' | 'mute';
export type HudRenderMode = 'faithful' | 'fast';

export type HardwareAccelerationPreference = 'no-preference' | 'prefer-hardware' | 'prefer-software';
/** Browser exports prefer hardware encoders by default; the probe still falls back to 'no-preference' when unsupported. */
export const DEFAULT_HARDWARE_ACCELERATION: HardwareAccelerationPreference = 'prefer-hardware';
const HARDWARE_ACCELERATION_VALUES: readonly string[] = ['no-preference', 'prefer-hardware', 'prefer-software'];
/** Returns a stored/explicit preference when valid, otherwise the default. Explicit 'no-preference' and 'prefer-software' are preserved. */
export function resolveHardwareAccelerationPreference(value: unknown): HardwareAccelerationPreference {
  return typeof value === 'string' && HARDWARE_ACCELERATION_VALUES.includes(value) ? (value as HardwareAccelerationPreference) : DEFAULT_HARDWARE_ACCELERATION;
}

export type ExportSettings = {
  container: 'mp4' | 'webm'; videoCodec: 'avc' | 'vp9' | 'vp8';
  pipeline: 'direct' | 'ffmpeg-remux' | 'ffmpeg-software' | 'ffmpeg-audio';
  width: number; height: number; fps: number; bitrate: number; audioBitrate: number;
  hardwareAcceleration: HardwareAccelerationPreference;
  audio: boolean; hud: boolean; hudRenderMode?: HudRenderMode; watermark?: boolean; animateScore: boolean; presentationDuration: number;
  start: number; end: number; entireChart: boolean; leadIn: number; tail: number;
  playbackSpeed?: number;
  audioSpeedMode?: AudioSpeedMode;
  mvEnabled: boolean; mvBrightness: number; mvFollowRuntimeBackground: boolean;
  /** Composites the decoded replay touch track from `ExportFiles.replayTouches` into exported frames. Absent/false leaves output unchanged. */
  replayTouchOverlay?: boolean;
  /** JSON of the chart intro/results config forwarded to the renderer. Absent leaves the renderer default (disabled) in place. */
  chartPresentationJson?: string;
  ffmpegInputLimitMiB?: number;
  renderPrefetch?: boolean;
  compiledFastPath?: boolean;
  bgmVolume: number; sfxVolume: number; crf: number;
  backend: 'auto' | 'cpu' | 'webgpu'; options: Array<[number, number]>;
};
export type ExportFiles = { engine: File; level: File; resources: File; skinName?: string; /** Per-category choices for a custom archive; absent keeps the engine defaults (bundled resources). */ resourceSelection?: ResourceSelection | null; nextSekaiSkin?: File | null; nextSekaiDefaults?: File | null; nextSekaiEngine?: File | null; presentation?: File | null; bgm?: File | null; mv?: File | null; mvUrl?: string; replayTouches?: File | null; /** Opt-in generated background jacket; absent keeps the selected background. */ pjsekaiBackground?: File | null; /** Look of the generated background; absent means `'v3'`. */ pjsekaiBackgroundVersion?: PjsekaiBackgroundVersion };
export type ExportPhase = 'preparation' | 'rendering' | 'encoder-flush' | 'video-encoding' | 'audio-encoding' | 'muxing' | 'finalization' | 'file-delivery' | 'completed' | 'failed' | 'cancelled';
export type FFmpegInitializationEvent = { stage: string; elapsedMs: number; url?: string; workerUrl?: string; status?: number; contentType?: string; error?: string; detail?: string };
export type ExportDiagnostics = {
  rendererWasmBytes?: number; ffmpegWasmBytes?: number; jsHeapBytes?: number;
  ffmpegEstimatedWorkingSetBytes?: number;
  videoQueueSize?: number; maxVideoQueueSize?: number; audioQueueSize?: number; pendingMuxWrites?: number;
  ffmpegStatus?: string; ffmpegProgressSeconds?: number; ffmpegInputBytes?: number; ffmpegOutputBytes?: number;
  ffmpegInitializationStage?: string; ffmpegInitializationElapsedMs?: number; ffmpegWorkerUrl?: string; ffmpegCoreUrl?: string; ffmpegWasmUrl?: string;
  ffmpegInitializationError?: string; ffmpegInitializationTrace?: FFmpegInitializationEvent[];
  deliveryStatus?: string; deliveredBytes?: number; watchdogWarnings: number;
  /** Latest watchdog observation, or the stall that ended the job. A stall is never reported as a user cancellation. */
  watchdog?: WatchdogRecord;
  mvDecodeMs?: number; mvCompositeMs?: number; mvFrameBytes?: number; mvFramesUpdated?: number; mvFrameBytesTotal?: number;
  renderPath?: 'direct-bitmap' | 'readback-composite' | 'cpu-fallback';
  adapterInfo?: string;
  textureUploadMs?: number;
  encodeSubmitMs?: number;
  mapAsyncWaitMs?: number;
  rgbaToRgbCopyMs?: number;
  transferToBitmapMs?: number;
  videoFrameCreateMs?: number;
  videoEncodeCallMs?: number;
};
export type ExportStageUpdate = {
  phase: ExportPhase; message?: string; phaseProgress?: number | null;
  ffmpegStatus?: string; ffmpegProgressSeconds?: number; ffmpegInputBytes?: number;
  ffmpegOutputBytes?: number; ffmpegWasmBytes?: number;
  ffmpegEstimatedWorkingSetBytes?: number;
  ffmpegInitializationEvent?: FFmpegInitializationEvent;
};
export type ExportTelemetry = {
  phase: ExportPhase; frames: number; totalFrames: number; chartTime: number;
  frameProgress: number; workflowStep: number; workflowSteps: number; phaseProgress: number | null; phaseElapsedMs: number; lastProgressElapsedMs: number;
  elapsedMs: number; throughput: number; etaSeconds: number | null;
  phaseTimingsMs: Partial<Record<ExportPhase, number>>;
  workerStatus: string; backend?: string; outputBytes: number;
  diagnostics: ExportDiagnostics;
  evaluationMs: number; rasterMs: number; encodingMs: number;
  message?: string;
  temporaryFile?: string;
};
export type ExportResult = {
  blob: Blob; frames: number; duration: number; codec: string; audio: boolean;
  extension: 'mp4' | 'webm'; warnings: string[]; telemetry: ExportTelemetry;
  /** Per-stage timings and environment facts for this export (instrumentation only). */
  stageRecord?: ExportStageRecord;
  range: { start: number; end: number; leadIn: number; policy: string };
  ffmpeg?: { encoders: string; version: string; elapsedMs: number; videoColorSpace?: VideoColorSpaceInit; arguments?: string[]; processingLog?: string; videoCopied?: boolean };
  deliveryMs?: number;
};
export const exportPresets = {
  compatibility: { container: 'mp4', videoCodec: 'avc', bitrate: 6000000, audioBitrate: 192000 },
  browser: { container: 'webm', videoCodec: 'vp9', bitrate: 6000000, audioBitrate: 128000 },
  archive: { container: 'webm', videoCodec: 'vp9', bitrate: 24000000, audioBitrate: 256000 },
  youtube: { container: 'mp4', videoCodec: 'avc', bitrate: 12000000, audioBitrate: 192000 }
} as const;
