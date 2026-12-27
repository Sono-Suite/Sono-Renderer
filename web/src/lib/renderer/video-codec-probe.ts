import { DEFAULT_HARDWARE_ACCELERATION } from './export-types.ts';

export interface VideoCodecProbeParams {
  width: number;
  height: number;
  fps: number;
  bitrate: number;
  hardwareAcceleration?: HardwarePreference;
  directMp4: boolean;
  software: boolean;
  videoCodec: 'avc' | 'vp8' | 'vp9';
}

type H264LevelLimit = {
  hex: string;
  maxMBPS: number;
  maxFS: number;
};

/**
 * ITU-T H.264 / ISO/IEC 14496-10 Annex A Table A-1 level limits
 * (macroblocks per second and max frame size in 16x16 macroblocks).
 */
const H264_LEVELS: readonly H264LevelLimit[] = [
  { hex: '1E', maxMBPS: 40_500, maxFS: 1_620 },      // Level 3.0
  { hex: '1F', maxMBPS: 108_000, maxFS: 3_600 },     // Level 3.1 (720p30)
  { hex: '20', maxMBPS: 216_000, maxFS: 5_120 },     // Level 3.2 (720p60)
  { hex: '28', maxMBPS: 245_760, maxFS: 8_192 },     // Level 4.0 (1080p30)
  { hex: '29', maxMBPS: 245_760, maxFS: 8_192 },     // Level 4.1
  { hex: '2A', maxMBPS: 522_240, maxFS: 8_704 },     // Level 4.2 (1080p60)
  { hex: '32', maxMBPS: 589_824, maxFS: 22_080 },    // Level 5.0
  { hex: '33', maxMBPS: 983_040, maxFS: 36_864 },    // Level 5.1 (1440p60)
  { hex: '34', maxMBPS: 2_073_600, maxFS: 36_864 },  // Level 5.2 (4K60)
  { hex: '3C', maxMBPS: 4_177_920, maxFS: 139_264 }, // Level 6.0
  { hex: '3D', maxMBPS: 8_355_840, maxFS: 139_264 }, // Level 6.1
  { hex: '3E', maxMBPS: 16_711_680, maxFS: 139_264 },// Level 6.2
];

/** Profiles ordered High -> Main -> Baseline for best compression efficiency. */
const H264_PROFILE_PREFIXES = ['6400', '4D00', '4200'] as const;

const H264_FALLBACK_CODEC = 'avc1.420034';

/**
 * Selects the lowest valid H.264 level hex byte for the given resolution and frame rate.
 */
export function selectH264LevelHex(width: number, height: number, fps: number): string {
  const mbsW = Math.ceil(Math.max(1, width) / 16);
  const mbsH = Math.ceil(Math.max(1, height) / 16);
  const frameMbs = mbsW * mbsH;
  const mbRate = frameMbs * Math.max(1, fps);

  for (const level of H264_LEVELS) {
    if (frameMbs <= level.maxFS && mbRate <= level.maxMBPS) {
      return level.hex;
    }
  }
  return H264_LEVELS[H264_LEVELS.length - 1].hex;
}

/**
 * Returns candidate H.264 codec strings ordered from lowest valid level
 * across High (`6400`), Main (`4D00`), and Baseline (`4200`) profiles,
 * plus `avc1.420034` as a compatibility fallback.
 */
export function h264CodecCandidates(width: number, height: number, fps: number): string[] {
  const levelHex = selectH264LevelHex(width, height, fps);
  const candidates = H264_PROFILE_PREFIXES.map((prefix) => `avc1.${prefix}${levelHex}`);
  if (!candidates.includes(H264_FALLBACK_CODEC)) {
    candidates.push(H264_FALLBACK_CODEC);
  }
  return candidates;
}

/**
 * Returns candidate codec strings for WebCodecs probing.
 * Preserves existing WebM VP9/VP8 selection behavior.
 */
export function videoCodecCandidates(params: Pick<VideoCodecProbeParams, 'width' | 'height' | 'fps' | 'directMp4' | 'software' | 'videoCodec'>): string[] {
  if (params.directMp4) {
    return h264CodecCandidates(params.width, params.height, params.fps);
  }
  return !params.software && params.videoCodec === 'vp8' ? ['vp8'] : ['vp09.00.10.08', 'vp8'];
}

/**
 * Probes WebCodecs `VideoEncoder` configurations, preferring:
 * 1. Caller `hardwareAcceleration` (defaults to `'prefer-hardware'`; falls back to `'no-preference'` if unsupported)
 * 2. `latencyMode: 'quality'` before `'realtime'`
 * 3. Codec candidates in order (`h264CodecCandidates` for MP4, VP9/VP8 for WebM)
 */
export async function probeVideoEncoderConfig(
  params: VideoCodecProbeParams,
  isConfigSupported: (config: VideoEncoderConfig) => Promise<{ supported?: boolean }> = (c) => VideoEncoder.isConfigSupported(c),
): Promise<VideoEncoderConfig | undefined> {
  const codecs = videoCodecCandidates(params);
  // Hardware is preferred by default but never required: 'no-preference' is always the final fallback.
  const preference = params.hardwareAcceleration ?? DEFAULT_HARDWARE_ACCELERATION;
  const hwPrefs: HardwarePreference[] =
    preference === 'no-preference'
      ? ['no-preference']
      : [preference, 'no-preference'];
  const latencyModes: LatencyMode[] = ['quality', 'realtime'];

  for (const hardwareAcceleration of hwPrefs) {
    for (const latencyMode of latencyModes) {
      for (const codec of codecs) {
        const candidate: VideoEncoderConfig = {
          codec,
          width: params.width,
          height: params.height,
          framerate: params.fps,
          bitrate: params.bitrate,
          latencyMode,
          hardwareAcceleration,
          ...(params.directMp4 ? { avc: { format: 'avc' as const } } : {}),
        };
        if ((await isConfigSupported(candidate)).supported) {
          return candidate;
        }
      }
    }
  }
  return undefined;
}
