/**
 * Maps browser watermark controls onto the renderer's `WatermarkConfig` JSON
 * (`set_watermark_config_json`). Serde defaults fill every field the UI does not
 * own, so the document only states the values this UI controls.
 */

import { DEFAULT_MOVING_SETTINGS, movingWatermarkError, movingWatermarkJson, movingWatermarkReady, type MovingWatermarkSettings } from './moving-watermark.ts';

export interface WatermarkRuntimeSettings {
  enabled: boolean;
  /** Fixed Sono-Renderer attribution switch; absent means on (renderer serde default). */
  attributionEnabled?: boolean;
  attributionFontSize: number;
  attributionOpacity: number;
  movingEnabled: boolean;
  movingText: string;
  /** Every moving-watermark control; absent keeps the plain text layer the settings above describe. */
  moving?: MovingWatermarkSettings;
}

/**
 * The four renderer watermark modes, identical to `WatermarkMode::id()` in
 * `src/watermark.rs`. The official browser UI offers only the first, second,
 * and last; `custom_only` is reachable through the adapter API.
 */
export type WatermarkModeId = 'default' | 'custom_with_default' | 'custom_only' | 'none';
export const WATERMARK_MODE_IDS: readonly WatermarkModeId[] = ['default', 'custom_with_default', 'custom_only', 'none'];

/** Switch values for a mode; mirrors `WatermarkMode::switches` in `src/watermark.rs`. */
export function watermarkModeSwitches(mode: WatermarkModeId): { enabled: boolean; attributionEnabled: boolean; movingEnabled: boolean } {
  switch (mode) {
    case 'default': return { enabled: true, attributionEnabled: true, movingEnabled: false };
    case 'custom_with_default': return { enabled: true, attributionEnabled: true, movingEnabled: true };
    case 'custom_only': return { enabled: true, attributionEnabled: false, movingEnabled: true };
    case 'none': return { enabled: false, attributionEnabled: true, movingEnabled: false };
  }
}

/** Mode for a pair of visibility switches, mirroring `WatermarkConfig::mode` (anything not listed is `none`). */
export function watermarkModeFromSwitches(enabled: boolean, movingEnabled: boolean, attributionEnabled = true): WatermarkModeId {
  if (enabled && attributionEnabled && !movingEnabled) return 'default';
  if (enabled && attributionEnabled && movingEnabled) return 'custom_with_default';
  if (enabled && !attributionEnabled && movingEnabled) return 'custom_only';
  return 'none';
}

/**
 * Master switch sent to the renderer: the watermark layer is on unless both visibility switches are off
 * (`WatermarkConfig::mode` shows no layer only for `none`).
 */
export function watermarkMasterEnabled(attributionEnabled: boolean, movingEnabled: boolean): boolean {
  return attributionEnabled || movingEnabled;
}

/**
 * Restores the two visibility switches from saved browser preferences.
 *
 * Profiles saved before `watermarkAttributionEnabled` existed stored only `watermarkEnabled`, which then
 * meant "no watermark at all" whatever the moving switch said. That result is kept by clearing the moving
 * switch on such a profile, so it renders exactly as it did; the moving text itself is preserved.
 */
export function watermarkSwitchesFromSavedPrefs(
  saved: { watermarkEnabled?: unknown; watermarkAttributionEnabled?: unknown; watermarkMovingEnabled?: unknown },
  fallback: { attributionEnabled: boolean; movingEnabled: boolean }
): { attributionEnabled: boolean; movingEnabled: boolean } {
  const hasAttributionSwitch = typeof saved.watermarkAttributionEnabled === 'boolean';
  const attributionEnabled = hasAttributionSwitch
    ? saved.watermarkAttributionEnabled as boolean
    : typeof saved.watermarkEnabled === 'boolean' ? saved.watermarkEnabled : fallback.attributionEnabled;
  let movingEnabled = typeof saved.watermarkMovingEnabled === 'boolean' ? saved.watermarkMovingEnabled : fallback.movingEnabled;
  if (!hasAttributionSwitch && saved.watermarkEnabled === false) movingEnabled = false;
  return { attributionEnabled, movingEnabled };
}

/** Saved with the preferences; sizes saved before the default became 42 px are dropped once. */
export const WATERMARK_SIZE_REVISION = 2;

/** The saved attribution size to restore, or `undefined` to keep the default. */
export function watermarkFontSizeFromSavedPrefs(saved: { watermarkFontSize?: unknown; watermarkSizeRevision?: unknown }): unknown {
  return saved.watermarkSizeRevision === WATERMARK_SIZE_REVISION ? saved.watermarkFontSize : undefined;
}

/** Plain-language name of the watermark mode the two switches select, for the render summary. */
export function watermarkModeLabel(attributionEnabled: boolean, movingEnabled: boolean): string {
  const mode = watermarkModeFromSwitches(watermarkMasterEnabled(attributionEnabled, movingEnabled), movingEnabled, attributionEnabled);
  switch (mode) {
    case 'default': return 'Attribution on';
    case 'custom_with_default': return 'Attribution and moving text';
    case 'custom_only': return 'Moving text only (attribution off)';
    case 'none': return 'Off';
  }
}

export const WATERMARK_FONT_SIZE_LIMITS = { min: 6, max: 96 } as const;
export const WATERMARK_OPACITY_LIMITS = { min: 0, max: 1 } as const;
export const WATERMARK_MOVING_TEXT_MAX_LENGTH = 1024;
/** Desktop attribution margin (`AttributionConfig::default`). */
const ATTRIBUTION_MARGIN = 10;

export const DEFAULT_WATERMARK_RUNTIME_SETTINGS: WatermarkRuntimeSettings = {
  enabled: true,
  attributionFontSize: 42,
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
  if (settings.movingEnabled && settings.moving) {
    return movingWatermarkError(settings.moving);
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
export function watermarkRuntimeConfigJson(settings: WatermarkRuntimeSettings, options: { profile?: boolean } = {}): string {
  const moving = settings.moving;
  // A profile records what the user chose, including an image that is not loaded in this session.
  // A render sends an image layer only once its PNG is in the renderer; otherwise it is left off or sent as text.
  const movingReady = !moving || options.profile === true || movingWatermarkReady(moving);
  const movingOn = settings.movingEnabled && movingReady;
  const movingJson = moving
    // An unused layer with blank text would still fail the renderer's validation, so it gets the default.
    ? movingWatermarkJson(
        movingReady ? (movingOn || moving.text.trim() ? moving : { ...moving, text: DEFAULT_MOVING_SETTINGS.text }) : { ...moving, contentKind: 'text', text: moving.text.trim() || DEFAULT_MOVING_SETTINGS.text },
        movingOn
      )
    : { enabled: movingOn, content: { kind: 'text', text: settings.movingText.trim() || (movingOn ? '' : DEFAULT_WATERMARK_RUNTIME_SETTINGS.movingText) } };
  const imageId = moving && movingReady && moving.contentKind === 'image' && (options.profile === true || movingOn) ? moving.imageAssetId : null;
  return JSON.stringify({
    enabled: settings.enabled,
    attribution: {
      enabled: settings.attributionEnabled ?? true,
      font: null,
      font_size: settings.attributionFontSize,
      opacity: settings.attributionOpacity,
      margin: ATTRIBUTION_MARGIN
    },
    moving: movingJson,
    // Renderer assets the config refers to; the PNG bytes are sent separately (insert_watermark_asset).
    assets: imageId ? { [imageId]: imageId } : {}
  });
}

/** True when the controls differ from the renderer defaults (used to decide whether a stale bundle matters). */
export function watermarkRuntimeIsDefault(settings: WatermarkRuntimeSettings): boolean {
  return settings.enabled === DEFAULT_WATERMARK_RUNTIME_SETTINGS.enabled
    && settings.attributionFontSize === DEFAULT_WATERMARK_RUNTIME_SETTINGS.attributionFontSize
    && settings.attributionOpacity === DEFAULT_WATERMARK_RUNTIME_SETTINGS.attributionOpacity
    && !settings.movingEnabled;
}
