/**
 * Pure preflight and summary model for the browser Quick Render workflow.
 *
 * Every check is derived from state the page already holds, so the same rules
 * gate the Export button and explain why it is disabled. Limits mirror the
 * page's own validation (`validateRenderSettings`, recording limits) so a
 * passing preflight does not hide a later rejection.
 */

import {
  ENCODER_PREFERENCE_LABELS,
  recommendEncoderPreference,
  type EncoderPreference
} from '../export-recommendation.ts';
import { watermarkModeLabel } from './watermark-runtime.ts';

export type PreflightStatus = 'ok' | 'warn' | 'error';

export interface PreflightCheck {
  id: string;
  label: string;
  status: PreflightStatus;
  /** Plain-language explanation of the current state. */
  message: string;
  /** What the user should do next; present for warnings and errors. */
  action?: string;
  /** Errors block rendering; warnings do not. */
  blocking: boolean;
}

export interface QuickRenderInput {
  levelName: string | null;
  engineName: string | null;
  usingBundledEngine: boolean;
  engineLoading: boolean;
  engineLoadError: string;
  resourcesAvailable: boolean;
  usingBundledResources: boolean;
  /**
   * Reasons a custom resource archive cannot render yet (a category still needs a choice,
   * or the archive is still being read). Empty or absent when nothing is missing.
   */
  resourceChoiceProblems?: string[];
  /** Automatic resource fallbacks in use (a warning, never blocking). */
  resourceFallbackNotes?: string[];
  width: number;
  height: number;
  fps: number;
  entireChart: boolean;
  start: number;
  end: number;
  /** Chart duration used when `entireChart` is on (audio length, schedule end, or the timeline fallback). */
  entireChartSeconds: number;
  exportMode: 'offline' | 'recording';
  webCodecsSupported: boolean;
  mediaRecorderSupported: boolean;
  recordingSeconds: number;
  container: 'webm' | 'mp4';
  pipeline: 'direct' | 'ffmpeg-remux' | 'ffmpeg-audio' | 'ffmpeg-software';
  streamToFile: boolean;
  savePickerSupported: boolean;
  mvEnabled: boolean;
  mvSourceSelected: boolean;
  replayTouchEnabled: boolean;
  replayTouchFileSelected: boolean;
  replayTouchReady: boolean;
  replayTouchError: string;
  /** Problem with the watermark text/size controls, or `null` when they can be applied. */
  watermarkError: string | null;
  audioFileName: string | null;
  audioSpeedMode: 'preserve-pitch' | 'pitch-shift' | 'mute';
  playbackSpeed: number;
  /** Whether any watermark layer is on (the renderer master switch). */
  watermarkEnabled: boolean;
  /** Attribution switch; with `watermarkMovingEnabled` it names the watermark mode in the summary. */
  watermarkAttributionEnabled?: boolean;
  watermarkMovingEnabled?: boolean;
  backendMode: 'auto' | 'cpu' | 'webgpu';
  busy: boolean;
  exporting: boolean;
  /** Current Encoder preference; when omitted, the encoder recommendation is not shown. */
  exportHardware?: EncoderPreference;
}

export const MAX_RECORDING_SECONDS = 600;
export const MAX_RECORDING_FRAMES = 120_000;
export const MAX_RENDER_DIMENSION = 4096;
export const MAX_RENDER_PIXELS = 16_777_216;
export const FOUR_K_PIXELS = 8_294_400;

const isInteger = (value: number) => Number.isInteger(Number(value));

/** Length in seconds that the export will cover, or `null` when the range is invalid. */
export function exportRangeSeconds(input: Pick<QuickRenderInput, 'entireChart' | 'start' | 'end' | 'entireChartSeconds'>): number | null {
  if (input.entireChart) {
    return Number.isFinite(input.entireChartSeconds) && input.entireChartSeconds > 0 ? input.entireChartSeconds : null;
  }
  const start = Number(input.start);
  const end = Number(input.end);
  if (!Number.isFinite(start) || !Number.isFinite(end) || start < 0 || end <= start) return null;
  return end - start;
}

/** Evaluate every Quick Render precondition in the order a user should fix them. */
export function buildPreflight(input: QuickRenderInput): PreflightCheck[] {
  const checks: PreflightCheck[] = [];
  const add = (check: PreflightCheck) => checks.push(check);

  if (input.exporting) {
    add({ id: 'busy', label: 'Render status', status: 'error', blocking: true, message: 'An export is already running.', action: 'Wait for it to finish, or cancel it.' });
  } else if (input.busy) {
    add({ id: 'busy', label: 'Render status', status: 'error', blocking: true, message: 'A frame is rendering or playback is running.', action: 'Pause playback or wait for the current frame to finish.' });
  }

  // Inputs
  if (input.levelName) {
    add({ id: 'level', label: 'Chart file', status: 'ok', blocking: false, message: input.levelName });
  } else {
    add({ id: 'level', label: 'Chart file', status: 'error', blocking: true, message: 'No chart file selected.', action: 'Choose a LevelData file (JSON, gzip JSON, or level ZIP) under Inputs.' });
  }

  if (input.engineLoadError) {
    add({ id: 'engine', label: 'Engine', status: 'error', blocking: true, message: input.engineLoadError, action: 'Choose another engine package under Advanced, or use the bundled engine.' });
  } else if (input.engineLoading) {
    add({ id: 'engine', label: 'Engine', status: 'warn', blocking: true, message: 'Loading engine settings…', action: 'Wait a moment; rendering starts when the engine is ready.' });
  } else if (input.engineName) {
    add({ id: 'engine', label: 'Engine', status: 'ok', blocking: false, message: input.usingBundledEngine ? `${input.engineName} (bundled)` : input.engineName });
  } else {
    add({ id: 'engine', label: 'Engine', status: 'error', blocking: true, message: 'No engine is selected.', action: 'Use the bundled Next SEKAI engine or choose an engine package under Advanced.' });
  }

  const resourceProblems = input.resourcesAvailable ? (input.resourceChoiceProblems ?? []) : [];
  if (resourceProblems.length > 0) {
    add({ id: 'resources', label: 'Skin and resources', status: 'error', blocking: true, message: resourceProblems.join(' '), action: 'Choose the missing resources under Custom resources.' });
  } else if (input.resourcesAvailable) {
    add({
      id: 'resources', label: 'Skin and resources', status: 'ok', blocking: false,
      message: input.usingBundledResources ? 'Bundled Next SEKAI resources' : 'Custom resource archive'
    });
  } else {
    add({ id: 'resources', label: 'Skin and resources', status: 'error', blocking: true, message: 'No resource archive is available.', action: 'Use the bundled engine, or choose an SCP resource archive under Advanced.' });
  }

  const fallbackNotes = input.resourcesAvailable ? (input.resourceFallbackNotes ?? []) : [];
  if (fallbackNotes.length > 0 && resourceProblems.length === 0) {
    add({ id: 'resource-fallbacks', label: 'Resource fallbacks', status: 'warn', blocking: false, message: fallbackNotes.join(' '), action: 'Choose a different item under Custom resources if this is not what you want.' });
  }

  // Output
  const width = Number(input.width);
  const height = Number(input.height);
  const dimensionsValid = isInteger(width) && isInteger(height) && width >= 1 && height >= 1 && width <= MAX_RENDER_DIMENSION && height <= MAX_RENDER_DIMENSION;
  if (!dimensionsValid) {
    add({ id: 'size', label: 'Output size', status: 'error', blocking: true, message: `Width and height must be whole numbers from 1 to ${MAX_RENDER_DIMENSION}.`, action: 'Fix the width or height under Output.' });
  } else if (width * height > MAX_RENDER_PIXELS) {
    add({ id: 'size', label: 'Output size', status: 'error', blocking: true, message: `${width}×${height} exceeds the browser pixel limit.`, action: 'Reduce the width or height under Output.' });
  } else if (width * height >= FOUR_K_PIXELS) {
    add({ id: 'size', label: 'Output size', status: 'warn', blocking: false, message: `${width}×${height} needs substantial browser memory.`, action: 'Direct file saving or a lower resolution helps if the browser runs out of memory.' });
  } else {
    add({ id: 'size', label: 'Output size', status: 'ok', blocking: false, message: `${width}×${height}` });
  }

  const fps = Number(input.fps);
  if (!isInteger(fps) || fps < 1 || fps > 240) {
    add({ id: 'fps', label: 'Frame rate', status: 'error', blocking: true, message: 'Frame rate must be a whole number from 1 to 240.', action: 'Fix the frame rate under Playback.' });
  } else {
    add({ id: 'fps', label: 'Frame rate', status: 'ok', blocking: false, message: `${fps} fps` });
  }

  // Range and mode
  const seconds = exportRangeSeconds(input);
  if (input.entireChart && seconds === null) {
    add({ id: 'range', label: 'Range', status: 'warn', blocking: false, message: 'Entire chart length is found during export. Indeterminate charts need a manual end.', action: 'Add music, or turn Entire chart off and set End under Output.' });
  } else if (seconds === null) {
    add({ id: 'range', label: 'Range', status: 'error', blocking: true, message: 'The end time must be after the start time.', action: 'Set End greater than Start under Output, or turn on Entire chart.' });
  } else if (input.exportMode === 'recording') {
    if (seconds > MAX_RECORDING_SECONDS) {
      add({ id: 'range', label: 'Range', status: 'error', blocking: true, message: `Real-time recording is limited to ${MAX_RECORDING_SECONDS} seconds.`, action: 'Shorten the range, or use offline export.' });
    } else if (Math.ceil(seconds * fps) > MAX_RECORDING_FRAMES) {
      add({ id: 'range', label: 'Range', status: 'error', blocking: true, message: `This range is more than ${MAX_RECORDING_FRAMES.toLocaleString('en-US')} frames.`, action: 'Shorten the range or lower the frame rate.' });
    } else {
      add({ id: 'range', label: 'Range', status: 'ok', blocking: false, message: `${seconds.toFixed(2)} s` });
    }
  } else {
    add({ id: 'range', label: 'Range', status: 'ok', blocking: false, message: input.entireChart ? `Entire chart (${seconds.toFixed(2)} s)` : `${seconds.toFixed(2)} s` });
  }

  if (input.exportMode === 'offline' && !input.webCodecsSupported) {
    add({ id: 'codec', label: 'Export method', status: 'error', blocking: true, message: 'This browser cannot encode video offline.', action: 'Switch Export method to real-time recording under Advanced.' });
  } else if (input.exportMode === 'recording' && !input.mediaRecorderSupported) {
    add({ id: 'codec', label: 'Export method', status: 'error', blocking: true, message: 'This browser cannot record canvas video.', action: 'Use a browser with MediaRecorder support, such as Chrome or Edge.' });
  } else if (input.exportMode === 'offline') {
    add({ id: 'codec', label: 'Export method', status: 'ok', blocking: false, message: `Offline ${input.container.toUpperCase()}` });
  } else {
    add({ id: 'codec', label: 'Export method', status: 'ok', blocking: false, message: 'Real-time WebM recording' });
  }

  if (input.exportMode === 'offline' && input.pipeline !== 'direct') {
    add({ id: 'ffmpeg', label: 'Encoding path', status: 'warn', blocking: false, message: 'Loads the FFmpeg module (about 32 MB) before rendering.', action: 'Expect a short download the first time.' });
  }

  if (input.streamToFile && !input.savePickerSupported) {
    add({ id: 'save', label: 'File saving', status: 'error', blocking: true, message: 'Direct file saving is not available in this browser.', action: 'Turn off Stream to selected file; the file will download instead.' });
  }

  // Audio, MV, replay touches
  if (input.watermarkError) {
    add({ id: 'watermark', label: 'Watermark', status: 'error', blocking: true, message: input.watermarkError, action: 'Correct the watermark controls under Look.' });
  }

  if (input.mvEnabled && !input.mvSourceSelected) {
    add({ id: 'mv', label: 'Music video', status: 'error', blocking: true, message: 'Music video is on but no video is chosen.', action: 'Choose a local video or enter a remote URL under Advanced, or turn the music video off.' });
  } else if (input.mvEnabled) {
    add({ id: 'mv', label: 'Music video', status: 'ok', blocking: false, message: 'Background video on' });
  }

  if (input.replayTouchEnabled && input.replayTouchFileSelected && input.replayTouchError) {
    add({ id: 'touch', label: 'Replay touches', status: 'error', blocking: true, message: input.replayTouchError, action: 'Choose a different replay file, or remove it to render without touches.' });
  } else if (input.replayTouchEnabled && input.replayTouchFileSelected && !input.replayTouchReady) {
    add({ id: 'touch', label: 'Replay touches', status: 'warn', blocking: true, message: 'The replay file is still being decoded.', action: 'Wait for it to finish, or remove it.' });
  } else if (input.replayTouchEnabled && !input.replayTouchFileSelected) {
    add({ id: 'touch', label: 'Replay touches', status: 'warn', blocking: false, message: 'No replay file selected, so no touches will be drawn.', action: 'Choose a replay file under Advanced, or turn replay touches off.' });
  }

  if (input.exportMode === 'offline' && input.exportHardware !== undefined) {
    const rec = recommendEncoderPreference(input.width, input.height, input.fps);
    const current = ENCODER_PREFERENCE_LABELS[input.exportHardware] ?? ENCODER_PREFERENCE_LABELS['no-preference'];
    if (rec.preference === input.exportHardware) {
      add({ id: 'encoder', label: 'Encoder preference', status: 'ok', blocking: false, message: `${current} (recommended for this output)` });
    } else {
      add({
        id: 'encoder',
        label: 'Encoder preference',
        status: 'warn',
        blocking: false,
        message: `${current}. ${rec.reason}`,
        action: `Set Encoder preference to ${ENCODER_PREFERENCE_LABELS[rec.preference]} if you want the recommendation.`
      });
    }
  }

  return checks;
}

/** True when no blocking check fails; the Export button is enabled only then. */
export function canStartRender(checks: readonly PreflightCheck[]): boolean {
  return !checks.some((check) => check.blocking && check.status === 'error')
    && !checks.some((check) => check.blocking && check.status === 'warn');
}

/** Checks that stop rendering, in display order. */
export function blockingChecks(checks: readonly PreflightCheck[]): PreflightCheck[] {
  return checks.filter((check) => check.blocking && check.status !== 'ok');
}

export interface RenderSummaryRow {
  label: string;
  value: string;
}

/** Plain-language summary of what the next render will produce. */
export function buildRenderSummary(input: QuickRenderInput): RenderSummaryRow[] {
  const seconds = exportRangeSeconds(input);
  const fps = Number(input.fps);
  const rows: RenderSummaryRow[] = [
    { label: 'Chart', value: input.levelName ?? 'Not selected' },
    { label: 'Engine', value: input.engineName ? (input.usingBundledEngine ? `${input.engineName} (bundled)` : input.engineName) : 'Not selected' },
    { label: 'Music', value: input.audioFileName ?? 'None' },
    { label: 'Background video', value: input.mvEnabled ? (input.mvSourceSelected ? 'On' : 'On, no video chosen') : 'Off' },
    { label: 'Output', value: `${input.width}×${input.height} · ${input.fps} fps` },
    {
      label: 'Format',
      value: input.exportMode === 'offline'
        ? `${input.container.toUpperCase()} (offline)`
        : 'WebM (real-time recording)'
    },
    {
      label: 'Length',
      value: seconds === null
        ? (input.entireChart ? 'Entire chart (found during export)' : 'Invalid range')
        : `${seconds.toFixed(2)} s · about ${Math.max(1, Math.ceil(seconds * (Number.isFinite(fps) ? fps : 0)))} frames`
    },
    { label: 'Audio', value: input.exportMode === 'offline' ? (input.audioSpeedMode === 'mute' ? 'Muted' : 'Included') : 'Recorded from the preview' },
    {
      label: 'Watermark',
      value: input.watermarkAttributionEnabled !== undefined && input.watermarkMovingEnabled !== undefined
        ? watermarkModeLabel(input.watermarkAttributionEnabled, input.watermarkMovingEnabled)
        : (input.watermarkEnabled ? 'Attribution on' : 'Off')
    },
    { label: 'Playback speed', value: `${Number(input.playbackSpeed).toFixed(2)}×` }
  ];
  return rows;
}
