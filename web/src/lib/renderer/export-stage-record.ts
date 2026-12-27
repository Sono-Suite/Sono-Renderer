import type { ExportDiagnostics, ExportSettings } from './export-types';

/**
 * Stage timing for one browser export. Instrumentation only: the accumulator is
 * updated with `performance.now()` deltas in the export loop and read once at
 * the end, so unused fields cost a few number additions per frame.
 *
 * Stages overlap (for example frame render wait includes the worker-side
 * evaluation, raster and readback reported in `workerStagesMs`), so the values
 * are not expected to sum to `totalMs`.
 */
export const EXPORT_STAGE_RECORD_SCHEMA = 'sono-export-stage-record/1';

export type ExportStageAccumulator = {
  /** Milliseconds from export start until the first output frame is ready to encode. */
  startupMs: number;
  /** Main-thread time awaiting `renderFrame` or its prefetched promise. */
  renderWaitMs: number;
  renderCount: number;
  /** Time blocked while the video encoder queue is at its cap. */
  videoQueueWaitMs: number;
  videoQueueWaits: number;
  /** Time blocked while the audio encoder queue is at its cap. */
  audioQueueWaitMs: number;
  /** Time blocked while more than 32 mux writes are pending. */
  muxWaitMs: number;
  /** Video queue depth sampled once per frame, after the frame is encoded. */
  videoQueueDepthSum: number;
  videoQueueDepthSamples: number;
  maxVideoQueueDepth: number;
  /** Audio mixing and audio encoder submission per frame. */
  audioMs: number;
  /** Muxer writes (`add`) for video and audio chunks. */
  muxMs: number;
  /** `output.finalize()` or spool `finish()`. */
  muxFinalizeMs: number;
  /** `video.flush()` plus `audio.flush()`. */
  flushMs: number;
  /** FFmpeg post-processing, including failed attempts. */
  ffmpegMs: number;
};

export function createExportStageAccumulator(): ExportStageAccumulator {
  return {
    startupMs: 0, renderWaitMs: 0, renderCount: 0,
    videoQueueWaitMs: 0, videoQueueWaits: 0, audioQueueWaitMs: 0, muxWaitMs: 0,
    videoQueueDepthSum: 0, videoQueueDepthSamples: 0, maxVideoQueueDepth: 0,
    audioMs: 0, muxMs: 0, muxFinalizeMs: 0, flushMs: 0, ffmpegMs: 0,
  };
}

/** Browser facts read from the worker global scope; values are recorded as reported, never interpreted. */
export type ExportStageEnvironment = {
  userAgent?: string;
  hardwareConcurrency?: number;
  /** Chromium-only hint; absent on other engines, so it is recorded as undefined. */
  deviceMemoryGiB?: number;
};

export type ExportStageRecordInput = {
  stages: ExportStageAccumulator;
  totalMs: number;
  frames: number;
  fps: number;
  codec: string;
  extension: 'mp4' | 'webm';
  audio: boolean;
  settings: ExportSettings;
  environment: ExportStageEnvironment;
  diagnostics: ExportDiagnostics;
  /** Worker-side evaluation and raster totals accumulated from per-frame timings. */
  evaluationMs: number;
  rasterMs: number;
  backend?: string;
};

export type ExportStageRecord = {
  schema: typeof EXPORT_STAGE_RECORD_SCHEMA;
  browser: { userAgent?: string; hardwareConcurrency?: number; deviceMemoryGiB?: number; adapterInfo?: string };
  settings: Record<string, unknown>;
  codec: string;
  extension: 'mp4' | 'webm';
  audio: boolean;
  backend?: string;
  frames: number;
  totalMs: number;
  msPerFrame: number | null;
  /** Main-thread stage totals; see the module comment on overlap. */
  stagesMs: Record<string, number>;
  /** Worker-side totals reported per frame by the renderer client (already cumulative in diagnostics). */
  workerStagesMs: Record<string, number>;
  queue: { maxVideoDepth: number; meanVideoDepth: number | null; videoWaits: number };
  renderCount: number;
};

const ms = (value: number | undefined) => (typeof value === 'number' && Number.isFinite(value) ? Math.round(value * 10) / 10 : 0);

/** Pure record builder: no browser or environment branching beyond reading the supplied values. */
export function buildExportStageRecord(input: ExportStageRecordInput): ExportStageRecord {
  const { stages: s, diagnostics: d, settings: st } = input;
  const settings: Record<string, unknown> = {
    container: st.container, videoCodec: st.videoCodec, pipeline: st.pipeline,
    width: st.width, height: st.height, fps: st.fps, bitrate: st.bitrate, audioBitrate: st.audioBitrate,
    crf: st.crf, hardwareAcceleration: st.hardwareAcceleration, backend: st.backend, audio: st.audio,
    entireChart: st.entireChart, renderPrefetch: st.renderPrefetch ?? true, mvEnabled: st.mvEnabled,
    replayTouchOverlay: Boolean(st.replayTouchOverlay),
  };
  return {
    schema: EXPORT_STAGE_RECORD_SCHEMA,
    browser: { userAgent: input.environment.userAgent, hardwareConcurrency: input.environment.hardwareConcurrency, deviceMemoryGiB: input.environment.deviceMemoryGiB, adapterInfo: d.adapterInfo },
    settings,
    codec: input.codec, extension: input.extension, audio: input.audio, backend: input.backend,
    frames: input.frames,
    totalMs: ms(input.totalMs),
    msPerFrame: input.frames > 0 ? Math.round((input.totalMs / input.frames) * 1000) / 1000 : null,
    stagesMs: {
      startup: ms(s.startupMs), frameRenderWait: ms(s.renderWaitMs), videoQueueWait: ms(s.videoQueueWaitMs),
      audioQueueWait: ms(s.audioQueueWaitMs), muxWait: ms(s.muxWaitMs), encodeCall: ms(d.videoEncodeCallMs),
      videoFrameCreate: ms(d.videoFrameCreateMs), audio: ms(s.audioMs), mux: ms(s.muxMs),
      muxFinalize: ms(s.muxFinalizeMs), flush: ms(s.flushMs), ffmpeg: ms(s.ffmpegMs),
    },
    workerStagesMs: {
      evaluation: ms(input.evaluationMs), raster: ms(input.rasterMs), textureUpload: ms(d.textureUploadMs), encodeSubmit: ms(d.encodeSubmitMs),
      mapAsyncWait: ms(d.mapAsyncWaitMs), rgbaToRgbCopy: ms(d.rgbaToRgbCopyMs), transferToBitmap: ms(d.transferToBitmapMs),
      mvDecode: ms(d.mvDecodeMs), mvComposite: ms(d.mvCompositeMs),
    },
    queue: {
      maxVideoDepth: s.maxVideoQueueDepth,
      meanVideoDepth: s.videoQueueDepthSamples > 0 ? Math.round((s.videoQueueDepthSum / s.videoQueueDepthSamples) * 100) / 100 : null,
      videoWaits: s.videoQueueWaits,
    },
    renderCount: s.renderCount,
  };
}
