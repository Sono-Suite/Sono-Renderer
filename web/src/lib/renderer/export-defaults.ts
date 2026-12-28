/**
 * The export container used until the user picks one. Chromium browsers encode
 * MP4 faster than WebM, so they default to MP4 when they can encode both its
 * H.264 video and its AAC audio; everything else defaults to WebM.
 */

export type ExportContainer = 'webm' | 'mp4';

export type EncoderSupportEnvironment = {
  userAgent: string;
  videoSupported: (config: VideoEncoderConfig) => Promise<{ supported?: boolean }>;
  audioSupported: (config: AudioEncoderConfig) => Promise<{ supported?: boolean }>;
};

function browserEnvironment(): EncoderSupportEnvironment | null {
  if (typeof VideoEncoder === 'undefined' || typeof AudioEncoder === 'undefined') return null;
  return {
    userAgent: navigator.userAgent,
    videoSupported: (config) => VideoEncoder.isConfigSupported(config),
    audioSupported: (config) => AudioEncoder.isConfigSupported(config)
  };
}

export async function defaultExportContainer(environment = browserEnvironment()): Promise<ExportContainer> {
  // Chromium engines identify as `Chrome/`; Firefox, Safari and every iOS browser do not.
  if (!environment || !/\bChrome\//.test(environment.userAgent)) return 'webm';
  try {
    const [video, audio] = await Promise.all([
      environment.videoSupported({ codec: 'avc1.42002a', width: 1920, height: 1080, bitrate: 6_000_000, framerate: 60 }),
      environment.audioSupported({ codec: 'mp4a.40.2', numberOfChannels: 2, sampleRate: 48_000, bitrate: 128_000 })
    ]);
    return video.supported && audio.supported ? 'mp4' : 'webm';
  } catch {
    return 'webm';
  }
}

/**
 * The container the user chose, or `undefined` to follow the default. Older
 * preferences saved the WebM default whether or not it was chosen, so only
 * their MP4 or VP8 selections count as a choice.
 */
export function savedExportContainer(saved: {
  exportContainer?: unknown;
  exportCodec?: unknown;
  exportContainerChosen?: unknown;
}): ExportContainer | undefined {
  const container = saved.exportContainer === 'webm' || saved.exportContainer === 'mp4' ? saved.exportContainer : undefined;
  if (typeof saved.exportContainerChosen === 'boolean') return saved.exportContainerChosen ? container : undefined;
  return container === 'mp4' || saved.exportCodec === 'vp8' ? container : undefined;
}
