/**
 * Shared Settings Architecture schema for Sono-Renderer (`v1.2.0`).
 *
 * Single canonical registry used by the browser Svelte frontend, the
 * experimental Svelte desktop frontend, and contract/parity tests.
 * Explicitly excludes deprecated `concurrent_sfx_prepass`.
 */

import { AUTO_SCALING_WARNING, DEFAULT_ASPECT_MODE, type AspectMode } from './aspect-mode.ts';
import { WATERMARK_FONT_WEIGHT } from './watermark-typography.ts';
import { DEFAULT_HARDWARE_ACCELERATION } from './export-types.ts';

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

/**
 * Browser `/renderer` status for a setting:
 * - `wired`: the value reaches the browser runtime (worker / WASM) and is covered by a consumer.
 * - `native-only`: depends on desktop-only capability (CUDA/NVDEC, NVENC, native VM, sono-gcc); the browser rejects or ignores it.
 * - `not-exposed`: intentionally has no browser control (app-level or owned by another UI).
 * - `unsupported`: a browser control would be dishonest until the runtime exposes the capability (see `browserNote`).
 */
export type BrowserSettingStatus = 'wired' | 'native-only' | 'not-exposed' | 'unsupported';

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
  /** Browser-only status; `undefined` means the setting is not part of the browser surface. */
  browserStatus?: BrowserSettingStatus;
  /** Explains a non-`wired` browser status in plain language. */
  browserNote?: string;
  /** Browser default when it differs from the canonical (desktop) default. */
  browserDefaultValue?: T;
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
    defaultValue: false,
    browserStatus: 'native-only',
    browserNote: 'Desktop host switch; the browser page is always the browser UI.'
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
    defaultValue: 'en',
    browserStatus: 'not-exposed',
    browserNote: 'No interface translations exist yet.'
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
    options: ['auto', 'cpu', 'webgpu'],
    defaultValue: 'auto',
    browserStatus: 'wired'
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
    max: 4096,
    integer: true,
    defaultValue: 960,
    browserStatus: 'wired'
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
    max: 4096,
    integer: true,
    defaultValue: 540,
    browserStatus: 'wired'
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
    defaultValue: 60,
    browserStatus: 'wired'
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
    defaultValue: true,
    browserStatus: 'native-only',
    browserNote: 'CUDA/NVDEC is desktop-only; the browser always decodes MV in software.',
    browserDefaultValue: false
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
    defaultValue: true,
    browserStatus: 'native-only',
    browserNote: 'Direct NVENC is desktop-only; the browser uses WebCodecs or FFmpeg.',
    browserDefaultValue: false
  },
  {
    id: 'exportHardware',
    label: 'Browser export hardware acceleration',
    description: 'Browser WebCodecs encoder preference. Prefers hardware encoders and falls back to software when unsupported.',
    category: 'Performance & Hardware',
    scope: 'Render',
    stability: 'stable',
    applyMode: 'rebuild',
    valueType: 'enum',
    options: ['no-preference', 'prefer-hardware', 'prefer-software'],
    defaultValue: DEFAULT_HARDWARE_ACCELERATION,
    browserStatus: 'wired'
  },
  {
    id: 'fastHud',
    label: 'Fast HUD mode',
    description: 'Uses the streamlined gameplay HUD rendering path.',
    category: 'Experiments',
    scope: 'Preview',
    stability: 'experimental',
    applyMode: 'live',
    valueType: 'boolean',
    defaultValue: false,
    browserStatus: 'wired'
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
    defaultValue: 1,
    browserStatus: 'wired'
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
    defaultValue: 1,
    browserStatus: 'wired'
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
    defaultValue: 18,
    browserStatus: 'wired'
  },

  // Presentation
  {
    id: 'hudEnabled',
    label: 'Show gameplay HUD overlay',
    description: 'Draws the score, combo and life HUD overlay. Separate from the intro and ending presentation.',
    category: 'Presentation',
    scope: 'Project',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'boolean',
    defaultValue: true,
    browserStatus: 'wired'
  },
  {
    id: 'presentationEnabled',
    label: 'Unified chart presentation',
    description: 'Master toggle for pre-chart intro and post-chart AP/ending screens.',
    category: 'Presentation',
    scope: 'Project',
    stability: 'experimental',
    applyMode: 'rebuild',
    valueType: 'boolean',
    defaultValue: false,
    browserStatus: 'not-exposed',
    browserNote: 'Presentation intro/ending controls are provided by the chart presentation UI.'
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
    warning: AUTO_SCALING_WARNING,
    browserStatus: 'unsupported',
    browserNote: 'The browser renderer has no presentation aspect-layout API yet, so the selection cannot reach the runtime. Exports use 16:9.'
  },

  // Watermark
  {
    id: 'watermarkEnabled',
    label: 'Show attribution watermark',
    description: 'Shows the fixed Sono-Renderer attribution badge. It is an embedded image, not live text.',
    category: 'Watermark',
    scope: 'Project',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'boolean',
    defaultValue: true,
    browserStatus: 'wired'
  },
  {
    id: 'watermarkMovingEnabled',
    label: 'Moving text watermark',
    description: 'Adds the optional moving text watermark. The attribution line stays fixed.',
    category: 'Watermark',
    scope: 'Project',
    stability: 'experimental',
    applyMode: 'live',
    valueType: 'boolean',
    defaultValue: false,
    browserStatus: 'wired'
  },
  {
    id: 'watermarkText',
    label: 'Moving watermark text',
    description: 'Text drawn by the optional moving watermark (used only when the moving text watermark is on).',
    category: 'Watermark',
    scope: 'Project',
    stability: 'experimental',
    applyMode: 'live',
    valueType: 'string',
    defaultValue: 'Sono-Renderer',
    browserStatus: 'wired'
  },
  {
    id: 'watermarkFontSize',
    label: 'Attribution font size',
    description: 'Size of the attribution line in pixels at 1080p; it scales with the output resolution.',
    category: 'Watermark',
    scope: 'Project',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'number',
    min: 6,
    max: 96,
    defaultValue: 42,
    browserStatus: 'wired'
  },
  {
    id: 'watermarkOpacity',
    label: 'Attribution opacity',
    description: 'Opacity of the attribution line (0 to 1).',
    category: 'Watermark',
    scope: 'Project',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'number',
    min: 0,
    max: 1,
    defaultValue: 0.72,
    browserStatus: 'wired'
  },
  {
    id: 'watermarkFontWeight',
    label: 'Watermark font weight',
    description: 'Not applicable: the attribution is an embedded image badge with no font weight. The moving text watermark uses Noto Sans JP ExtraBold 800.',
    category: 'Watermark',
    scope: 'Project',
    stability: 'stable',
    applyMode: 'live',
    valueType: 'number',
    min: 100,
    max: 900,
    integer: true,
    defaultValue: WATERMARK_FONT_WEIGHT,
    browserStatus: 'unsupported',
    browserNote: 'The attribution is an embedded image badge; it has no font weight setting. Only the moving text watermark uses Noto Sans JP.'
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
    defaultValue: false,
    browserStatus: 'wired'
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
    defaultValue: false,
    browserStatus: 'unsupported',
    browserNote: 'The WebGPU renderer only honours blur modes in its debug-validation path; no browser runtime route exists yet.'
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
    defaultValue: false,
    browserStatus: 'unsupported',
    browserNote: 'No browser runtime toggle exists; particle blend modes come from the chart data.'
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
    defaultValue: 'interpreter',
    browserStatus: 'native-only',
    browserNote: 'The browser runs the optimized interpreter only; sono-gcc is rejected by the browser adapter.'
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
    defaultValue: false,
    browserStatus: 'native-only',
    browserNote: 'Experimental VM extensions are native-only; the browser adapter rejects them.'
  }
] as const;

const DEFINITION_MAP = new Map<string, SettingDefinition>(
  SETTING_DEFINITIONS.map((def) => [def.id, def])
);

/**
 * Canonical default for the browser `/renderer` surface. Settings that are native-only
 * use their desktop default unless the entry declares `browserDefaultValue`.
 */
export function browserDefaultSettingValue<T = unknown>(id: string): T {
  const def = DEFINITION_MAP.get(id);
  if (!def) {
    throw new Error(`Unknown setting id: ${id}`);
  }
  return (def.browserDefaultValue ?? def.defaultValue) as T;
}

/** Browser status for a setting ID, or `undefined` when the entry is not part of the browser surface. */
export function browserSettingStatus(id: string): BrowserSettingStatus | undefined {
  return DEFINITION_MAP.get(id)?.browserStatus;
}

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

/** Return the canonical default for a setting ID. Throws for unknown IDs so typos fail loudly. */
export function defaultSettingValue<T = unknown>(id: string): T {
  const def = DEFINITION_MAP.get(id);
  if (!def) {
    throw new Error(`Unknown setting id: ${id}`);
  }
  return def.defaultValue as T;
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
