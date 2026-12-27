/**
 * Shared Settings Architecture schema for Sono-Renderer (`v1.2.0`).
 *
 * Single canonical registry used by the browser Svelte frontend, the
 * experimental Svelte desktop frontend, and contract/parity tests.
 * Explicitly excludes deprecated `concurrent_sfx_prepass`.
 */

import { AUTO_SCALING_WARNING, DEFAULT_ASPECT_MODE, type AspectMode } from './aspect-mode.ts';
import { ATTRIBUTION_TEXT, WATERMARK_FONT_WEIGHT } from './watermark-typography.ts';

export type SettingsCategory =
  | 'General'
  | 'Rendering'
  | 'Performance & Hardware'
  | 'Audio & Video'
  | 'Presentation'
  | 'Watermark'
  | 'Experiments'
  | 'Advanced';

export type SettingsScope = 'AppPref' | 'Project' | 'Render' | 'Preview';

export type SettingsStability = 'stable' | 'experimental' | 'ultra-experimental';

export type SettingsApplyMode = 'live' | 'rebuild' | 'restart';

export type SettingValueType = 'boolean' | 'number' | 'string' | 'enum';

export interface SettingDefinition<T = unknown> {
  id: string;
  label: string;
  description: string;
  category: SettingsCategory;
  scope: SettingsScope;
  stability: SettingsStability;
  applyMode: SettingsApplyMode;
  valueType: SettingValueType;
  defaultValue: T;
  options?: readonly string[];
  min?: number;
  max?: number;
  integer?: boolean;
  warning?: string;
}

export const SETTINGS_CATEGORIES: readonly SettingsCategory[] = [
  'General',
  'Rendering',
  'Performance & Hardware',
  'Audio & Video',
  'Presentation',
  'Watermark',
  'Experiments',
  'Advanced'
] as const;

export const SETTING_DEFINITIONS: readonly SettingDefinition[] = [
  // General
  {
    id: 'experimentalSvelteUi',
    label: 'Experimental Svelte desktop UI',
    description: 'Switches the desktop host between stable egui and the experimental wry/tao Svelte UI.',
    category: 'General',
    scope: 'AppPref',
    stability: 'experimental',
    applyMode: 'restart',
    valueType: 'boolean',
    defaultValue: false
  },
  {
    id: 'locale',
    label: 'Interface language',
    description: 'Preferred language for metadata and UI labels.',
    category: 'General',
    scope: 'AppPref',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'string',
    defaultValue: 'en'
  },

  // Rendering
  {
    id: 'backend',
    label: 'Rendering backend',
    description: 'Selects CPU or GPU rasterization.',
    category: 'Rendering',
    scope: 'Render',
    stability: 'stable',
    applyMode: 'rebuild',
    valueType: 'enum',
    options: ['auto', 'cpu', 'wgpu', 'webgpu'],
    defaultValue: 'auto'
  },
  {
    id: 'width',
    label: 'Output width',
    description: 'Horizontal resolution in pixels.',
    category: 'Rendering',
    scope: 'Render',
    stability: 'stable',
    applyMode: 'rebuild',
    valueType: 'number',
    min: 1,
    max: 8192,
    integer: true,
    defaultValue: 1920
  },
  {
    id: 'height',
    label: 'Output height',
    description: 'Vertical resolution in pixels.',
    category: 'Rendering',
    scope: 'Render',
    stability: 'stable',
    applyMode: 'rebuild',
    valueType: 'number',
    min: 1,
    max: 8192,
    integer: true,
    defaultValue: 1080
  },
  {
    id: 'fps',
    label: 'Frame rate (FPS)',
    description: 'Output frame rate.',
    category: 'Rendering',
    scope: 'Render',
    stability: 'stable',
    applyMode: 'rebuild',
    valueType: 'number',
    min: 1,
    max: 240,
    integer: true,
    defaultValue: 60
  },

  // Performance & Hardware
  {
    id: 'hwMvDecode',
    label: 'Hardware MV decoding (CUDA/NVDEC)',
    description: 'Prefers CUDA/NVDEC MV decode with automatic software NV12 fallback.',
    category: 'Performance & Hardware',
    scope: 'Render',
    stability: 'stable',
    applyMode: 'rebuild',
    valueType: 'boolean',
    defaultValue: true
  },
  {
    id: 'hwVideoEncode',
    label: 'Hardware video encoding (Direct NVENC)',
    description: 'Prefers Direct NVENC H.264 encode with automatic FFmpeg fallback.',
    category: 'Performance & Hardware',
    scope: 'Render',
    stability: 'stable',
    applyMode: 'rebuild',
    valueType: 'boolean',
    defaultValue: true
  },
  {
    id: 'fastHud',
    label: 'Fast HUD mode',
    description: 'Uses the streamlined gameplay HUD rendering path.',
    category: 'Performance & Hardware',
    scope: 'Preview',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'boolean',
    defaultValue: false
  },

  // Audio & Video
  {
    id: 'bgmVolume',
    label: 'Music volume',
    description: 'Background music gain (0.0 to 1.0).',
    category: 'Audio & Video',
    scope: 'Project',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'number',
    min: 0,
    max: 1,
    defaultValue: 1
  },
  {
    id: 'sfxVolume',
    label: 'Watch SFX volume',
    description: 'Sound effects gain (0.0 to 1.0).',
    category: 'Audio & Video',
    scope: 'Project',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'number',
    min: 0,
    max: 1,
    defaultValue: 1
  },
  {
    id: 'videoCrf',
    label: 'Video quality (CRF)',
    description: 'Constant rate factor for H.264/VP9 encoding (lower is higher quality).',
    category: 'Audio & Video',
    scope: 'Render',
    stability: 'stable',
    applyMode: 'rebuild',
    valueType: 'number',
    min: 0,
    max: 51,
    integer: true,
    defaultValue: 18
  },

  // Presentation
  {
    id: 'presentationEnabled',
    label: 'Unified chart presentation',
    description: 'Master toggle for pre-chart intro and post-chart AP/ending screens.',
    category: 'Presentation',
    scope: 'Project',
    stability: 'stable',
    applyMode: 'rebuild',
    valueType: 'boolean',
    defaultValue: false
  },
  {
    id: 'aspectMode',
    label: 'Presentation aspect mode',
    description: 'Selects 16:9 (default), 4:3 (experimental), or auto-scaling (ultra-experimental).',
    category: 'Presentation',
    scope: 'Project',
    stability: 'ultra-experimental',
    applyMode: 'rebuild',
    valueType: 'enum',
    options: ['16:9', '4:3', 'auto'] satisfies AspectMode[],
    defaultValue: DEFAULT_ASPECT_MODE,
    warning: AUTO_SCALING_WARNING
  },

  // Watermark
  {
    id: 'watermarkEnabled',
    label: 'Show attribution watermark',
    description: 'Toggles the Noto Sans JP ExtraBold 800 watermark layer.',
    category: 'Watermark',
    scope: 'Project',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'boolean',
    defaultValue: true
  },
  {
    id: 'watermarkText',
    label: 'Watermark text',
    description: 'Default attribution text rendered with bundled Noto Sans JP ExtraBold.',
    category: 'Watermark',
    scope: 'Project',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'string',
    defaultValue: ATTRIBUTION_TEXT
  },
  {
    id: 'watermarkFontWeight',
    label: 'Watermark font weight',
    description: 'Variable font weight locked to ExtraBold 800 by default.',
    category: 'Watermark',
    scope: 'Project',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'number',
    min: 100,
    max: 900,
    integer: true,
    defaultValue: WATERMARK_FONT_WEIGHT
  },

  // Experiments
  {
    id: 'replayTouchEnabled',
    label: 'Replay touch visualization',
    description: 'Draws authentic Sonolus replay touch rings when touch data is present.',
    category: 'Experiments',
    scope: 'Preview',
    stability: 'experimental',
    applyMode: 'live',
    valueType: 'boolean',
    defaultValue: false
  },
  {
    id: 'experimentalHalfResolutionBlur',
    label: 'Half-resolution blur',
    description: 'Runs UI glow/backlight blur passes at half resolution.',
    category: 'Experiments',
    scope: 'Preview',
    stability: 'experimental',
    applyMode: 'rebuild',
    valueType: 'boolean',
    defaultValue: false
  },
  {
    id: 'additiveBlending',
    label: 'Additive particle blending',
    description: 'Enables opt-in additive particle blending.',
    category: 'Experiments',
    scope: 'Render',
    stability: 'experimental',
    applyMode: 'rebuild',
    valueType: 'boolean',
    defaultValue: false
  },

  // Advanced
  {
    id: 'executionMode',
    label: 'Watch execution mode',
    description: 'Selects optimized interpreter (default) or experimental sono-gcc.',
    category: 'Advanced',
    scope: 'Render',
    stability: 'experimental',
    applyMode: 'rebuild',
    valueType: 'enum',
    options: ['interpreter', 'sono-gcc'],
    defaultValue: 'interpreter'
  },
  {
    id: 'experimentalVmEnabled',
    label: 'Experimental VM functionality',
    description: 'Opt-in interpreter-only experimental VM extensions.',
    category: 'Advanced',
    scope: 'Render',
    stability: 'experimental',
    applyMode: 'rebuild',
    valueType: 'boolean',
    defaultValue: false
  }
] as const;

const DEFINITION_MAP = new Map<string, SettingDefinition>(
  SETTING_DEFINITIONS.map((def) => [def.id, def])
);

/** Return a map of default setting values filtered to the given `scope`. */
export function defaultSettingsByScope(scope: SettingsScope): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const def of SETTING_DEFINITIONS) {
    if (def.scope === scope) {
      out[def.id] = def.defaultValue;
    }
  }
  return out;
}

/** Validate a single setting value by canonical ID. Returns an error string or `null`. */
export function validateSettingValue(id: string, value: unknown): string | null {
  const def = DEFINITION_MAP.get(id);
  if (!def) {
    return `Unknown setting id: ${id}`;
  }
  if (def.valueType === 'boolean') {
    return typeof value === 'boolean' ? null : `${id} must be a boolean`;
  }
  if (def.valueType === 'string') {
    return typeof value === 'string' ? null : `${id} must be a string`;
  }
  if (def.valueType === 'enum') {
    if (typeof value !== 'string' || !def.options?.includes(value)) {
      return `${id} must be one of: ${(def.options ?? []).join(', ')}`;
    }
    return null;
  }
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    return `${id} must be a finite number`;
  }
  if (def.integer && !Number.isInteger(value)) {
    return `${id} must be an integer`;
  }
  if (def.min !== undefined && value < def.min) {
    return `${id} must be >= ${def.min}`;
  }
  if (def.max !== undefined && value > def.max) {
    return `${id} must be <= ${def.max}`;
  }
  return null;
}

/** Validate every key/value entry in a settings snapshot. Returns all error messages. */
export function validateSettingsSnapshot(snapshot: Record<string, unknown>): string[] {
  const errors: string[] = [];
  for (const [id, value] of Object.entries(snapshot)) {
    const err = validateSettingValue(id, value);
    if (err) errors.push(err);
  }
  return errors;
}

/** Group all canonical setting definitions by `SettingsCategory`. */
export function groupSettingsByCategory(): Record<SettingsCategory, SettingDefinition[]> {
  const groups = Object.fromEntries(
    SETTINGS_CATEGORIES.map((category) => [category, [] as SettingDefinition[]])
  ) as Record<SettingsCategory, SettingDefinition[]>;
  for (const def of SETTING_DEFINITIONS) {
    groups[def.category].push(def);
  }
  return groups;
}
