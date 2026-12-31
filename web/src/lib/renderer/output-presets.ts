/** One-click output sizes, frame rates and presets for the browser export. */

export const outputSizes = [
  { name: '480p', width: 854, height: 480 },
  { name: '540p', width: 960, height: 540 },
  { name: '720p', width: 1280, height: 720 },
  { name: '1080p', width: 1920, height: 1080 },
  { name: '1440p', width: 2560, height: 1440 },
  { name: '4K', width: 3840, height: 2160 },
  { name: 'Vertical 720p', width: 720, height: 1280 },
  { name: 'Vertical 1080p', width: 1080, height: 1920 },
  { name: 'Square 1080p', width: 1080, height: 1080 }
] as const;

export const outputFrameRates = [24, 30, 60, 120] as const;

export const outputPresets = [
  { name: 'Quick draft', width: 1280, height: 720, fps: 30, bitrate: 2000000 },
  { name: 'Standard', width: 1920, height: 1080, fps: 60, bitrate: 6000000 },
  { name: 'Sharp', width: 2560, height: 1440, fps: 60, bitrate: 12000000 },
  { name: '4K', width: 3840, height: 2160, fps: 60, bitrate: 24000000 },
  { name: 'Vertical short', width: 1080, height: 1920, fps: 60, bitrate: 12000000 }
] as const;
