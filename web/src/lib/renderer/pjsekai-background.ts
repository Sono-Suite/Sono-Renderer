/**
 * Opt-in generated background from a square jacket image.
 *
 * The four PNG assets are third-party files (see assets/pjsekai-background/README.md).
 * They are served from web/static/pjsekai-background/ and fetched only when the user
 * opts in. They are never embedded in the WASM. Remove this module, the static folder
 * and the `pjsekai-background` cargo feature to drop the option entirely.
 */
import { RESOURCE_NEXT_SEKAI_DEFAULT } from './resource-archive.ts';

/** Asset files the WASM generator takes, in the order `set_pjsekai_background` expects them. */
export const PJSEKAI_BACKGROUND_ASSETS = ['background-base.png', 'side-mask.png', 'mask.png', 'frame.png'] as const;

/**
 * The v3 (new UI) layers, in the order `set_pjsekai_background_v3` expects them after the
 * base art: base, side cover, side mask, centre cover, centre mask, windows, bottom.
 * Paths are relative to the bundled folder.
 */
export const PJSEKAI_BACKGROUND_V3_ASSETS = [
  'v3/base.png',
  'v3/side_cover.png',
  'v3/side_mask.png',
  'v3/center_cover.png',
  'v3/center_mask.png',
  'v3/windows.png',
  'v3/bottom.png'
] as const;

/** Which generated look to use. `v3` (new UI) is the default; `v1` (old UI) is kept for older settings. */
export type PjsekaiBackgroundVersion = 'v1' | 'v3';

/** The version used when none is given. */
export const PJSEKAI_BACKGROUND_DEFAULT_VERSION: PjsekaiBackgroundVersion = 'v3';

export const PJSEKAI_BACKGROUND_DIRECTORY = 'pjsekai-background';

/** Accepted jacket types. The WASM side enforces the square and size rules. */
export const PJSEKAI_JACKET_ACCEPT = 'image/png,image/jpeg';

/** URL of one bundled asset, following the renderer's base-path convention. */
export function pjsekaiBackgroundAssetUrl(
  basePath: string,
  name: (typeof PJSEKAI_BACKGROUND_ASSETS)[number] | (typeof PJSEKAI_BACKGROUND_V3_ASSETS)[number]
): string {
  const base = basePath ? `/${basePath.replace(/^\/+|\/+$/g, '')}/` : '/';
  return `${base}${PJSEKAI_BACKGROUND_DIRECTORY}/${name}`;
}

/**
 * The generated background applies only to the Next SEKAI default background. Choosing
 * None or another background turns the option off.
 */
export function pjsekaiBackgroundAllowed(backgroundChoice: string | null | undefined): boolean {
  return backgroundChoice === RESOURCE_NEXT_SEKAI_DEFAULT;
}

/**
 * Cache key for the generated background: empty when inactive. A change of jacket,
 * of the version or of the on/off state makes the resources reload.
 */
export function pjsekaiBackgroundKey(
  jacket: { name: string; size: number; lastModified: number } | null,
  version: PjsekaiBackgroundVersion = PJSEKAI_BACKGROUND_DEFAULT_VERSION
): string {
  if (!jacket) return '';
  return `${jacket.name}\u0000${jacket.size}\u0000${jacket.lastModified}\u0000${version}`;
}
