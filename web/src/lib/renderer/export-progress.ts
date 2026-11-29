import type { ExportPhase } from './export-types';

export const exportPhases: readonly ExportPhase[] = [
  'preparation', 'rendering', 'encoder-flush', 'video-encoding', 'audio-encoding', 'muxing',
  'finalization', 'file-delivery', 'completed', 'failed', 'cancelled'
];

/** ETA covers frame rendering only. Post-render phases never inherit a zero estimate. */
export function frameRenderEtaSeconds(phase: ExportPhase, frames: number, totalFrames: number, framesPerSecond: number): number | null {
  if (phase !== 'rendering' || totalFrames <= 0 || frames <= 0 || frames >= totalFrames || !Number.isFinite(framesPerSecond) || framesPerSecond <= 0) return null;
  return (totalFrames - frames) / framesPerSecond;
}

export function watchdogDiagnostic(quietMs: number, warningCount: number) {
  const nextWarning = Math.min(3, Math.floor(quietMs / 15000));
  if (nextWarning <= warningCount) return undefined;
  const seconds = Math.floor(quietMs / 1000);
  return {
    warningCount: nextWarning,
    workerStatus: `long operation; no phase progress for ${seconds} s (diagnostic only)`,
    message: 'The current phase has not reported progress. It remains active and will not be cancelled automatically.'
  };
}

export function workflowStepCount(usesFfmpeg: boolean, pipeline: 'direct' | 'ffmpeg-remux' | 'ffmpeg-software' | 'ffmpeg-audio', audioIncluded: boolean): number {
  if (!usesFfmpeg) return 7;
  return pipeline === 'ffmpeg-remux' ? 9 : (pipeline === 'ffmpeg-audio' && !audioIncluded ? 7 : 10);
}
