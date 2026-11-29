export const DEFAULT_FFMPEG_INPUT_LIMIT_MIB = 128;
export const MAX_FFMPEG_INPUT_LIMIT_MIB = 1024;
export const FFMPEG_STAGING_WORKING_SET_LIMIT_BYTES = 1024 * 1024 * 1024;

const MIB = 1024 * 1024;
const FFMPEG_RUNTIME_RESERVE_BYTES = 32 * MIB;

export type FfmpegInputBudget = {
  inputLimitBytes: number;
  estimatedWorkingSetBytes: number;
};

/**
 * FFmpeg.wasm's current path stages video/audio into MEMFS, keeps the encoded
 * result there, reads it back into JS, and may build another MP4 in Mediabunny.
 * This deliberately overestimates those full-buffer stages and rejects large
 * requests before arrayBuffer(), FFmpeg worker startup, or rendering begins.
 */
export function checkFfmpegInputBudget(
  videoInputBytes: number,
  pcmInputBytes: number,
  estimatedOutputBytes: number,
  configuredLimitMiB = DEFAULT_FFMPEG_INPUT_LIMIT_MIB
): FfmpegInputBudget {
  if (!Number.isSafeInteger(configuredLimitMiB) || configuredLimitMiB < 1 || configuredLimitMiB > MAX_FFMPEG_INPUT_LIMIT_MIB) {
    throw new Error(`FFmpeg input limit must be an integer from 1 to ${MAX_FFMPEG_INPUT_LIMIT_MIB} MiB.`);
  }
  if (![videoInputBytes, pcmInputBytes, estimatedOutputBytes].every((value) => Number.isSafeInteger(value) && value >= 0)) {
    throw new Error('FFmpeg compatibility input sizes are invalid.');
  }
  const inputLimitBytes = configuredLimitMiB * MIB;
  const inputBytes = videoInputBytes + pcmInputBytes;
  if (inputBytes > inputLimitBytes) {
    throw new Error(`FFmpeg compatibility inputs are ${(inputBytes / MIB).toFixed(1)} MiB, above the configured ${configuredLimitMiB} MiB limit. Lower bitrate, shorten the range, choose direct export, or raise the setting only when you have memory headroom.`);
  }
  // Input payloads occupy their source Blob/OPFS range and a MEMFS copy; the
  // output occupies MEMFS, a readback Blob, and a possible normalized MP4.
  const estimatedWorkingSetBytes = FFMPEG_RUNTIME_RESERVE_BYTES
    + videoInputBytes * 2
    + pcmInputBytes * 2
    + estimatedOutputBytes * 3;
  if (!Number.isSafeInteger(estimatedWorkingSetBytes) || estimatedWorkingSetBytes > FFMPEG_STAGING_WORKING_SET_LIMIT_BYTES) {
    throw new Error(`This FFmpeg/WASM job is estimated to stage ${(estimatedWorkingSetBytes / MIB).toFixed(0)} MiB across input, FFmpeg memory, output readback, and MP4 normalization. The compatibility path has a 1 GiB projected working-set guard; shorten the range, lower resolution/bitrate, or use direct export. A 1 GiB input limit does not mean a 1 GiB file is safe to process.`);
  }
  return { inputLimitBytes, estimatedWorkingSetBytes };
}
