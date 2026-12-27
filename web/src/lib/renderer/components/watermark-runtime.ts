/**
 * Maps browser watermark controls onto the renderer's `WatermarkConfig` JSON
 * (`set_watermark_config_json`). Serde defaults fill every field the UI does not
 * own, so the document only states the values this UI controls.
 */

export interface WatermarkRuntimeSettings {
  enabled: boolean;
  attributionFontSize: number;
  attributionOpacity: number;
  movingEnabled: boolean;
  movingText: string;
}

export const WATERMARK_FONT_SIZE_LIMITS = { min: 6, max: 96 } as const;
export const WATERMARK_OPACITY_LIMITS = { min: 0, max: 1 } as const;
export const WATERMARK_MOVING_TEXT_MAX_LENGTH = 64;
/** Desktop attribution margin (`AttributionConfig::default`). */
const ATTRIBUTION_MARGIN = 10;

export const DEFAULT_WATERMARK_RUNTIME_SETTINGS: WatermarkRuntimeSettings = {
  enabled: true,
  attributionFontSize: 27,
  attributionOpacity: 0.72,
  movingEnabled: false,
  movingText: 'Sono-Renderer'
};

/** Return the first user-facing problem with the watermark controls, or `null` when they can be applied. */
export function watermarkRuntimeError(settings: WatermarkRuntimeSettings): string | null {
  const { min: minSize, max: maxSize } = WATERMARK_FONT_SIZE_LIMITS;
  if (!Number.isFinite(settings.attributionFontSize) || settings.attributionFontSize < minSize || settings.attributionFontSize > maxSize) {
    return `Attribution font size must be between ${minSize} and ${maxSize} px.`;
  }
  if (!Number.isFinite(settings.attributionOpacity) || settings.attributionOpacity < 0 || settings.attributionOpacity > 1) {
    return 'Attribution opacity must be between 0 and 1.';
  }
  if (settings.movingEnabled) {
    const text = settings.movingText.trim();
    if (text.length === 0) return 'The moving watermark needs text. Enter the text or turn the moving watermark off.';
    if (text.length > WATERMARK_MOVING_TEXT_MAX_LENGTH) return `Moving watermark text is limited to ${WATERMARK_MOVING_TEXT_MAX_LENGTH} characters.`;
    if (/[\r\n]/.test(text)) return 'Moving watermark text must be a single line.';
  }
  return null;
}

/** Serialize the watermark controls as the renderer's `WatermarkConfig` JSON. */
export function watermarkRuntimeConfigJson(settings: WatermarkRuntimeSettings): string {
  return JSON.stringify({
    enabled: settings.enabled,
    attribution: {
      font: null,
      font_size: settings.attributionFontSize,
      opacity: settings.attributionOpacity,
      margin: ATTRIBUTION_MARGIN
    },
    moving: {
      enabled: settings.movingEnabled,
      content: { kind: 'text', text: settings.movingText.trim() }
    }
  });
}

/** True when the controls differ from the renderer defaults (used to decide whether a stale bundle matters). */
export function watermarkRuntimeIsDefault(settings: WatermarkRuntimeSettings): boolean {
  return settings.enabled === DEFAULT_WATERMARK_RUNTIME_SETTINGS.enabled
    && settings.attributionFontSize === DEFAULT_WATERMARK_RUNTIME_SETTINGS.attributionFontSize
    && settings.attributionOpacity === DEFAULT_WATERMARK_RUNTIME_SETTINGS.attributionOpacity
    && !settings.movingEnabled;
}
