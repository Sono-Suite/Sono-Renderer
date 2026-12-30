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

export const PJSEKAI_BACKGROUND_DIRECTORY = 'pjsekai-background';

/** Accepted jacket types. The WASM side enforces the square and size rules. */
export const PJSEKAI_JACKET_ACCEPT = 'image/png,image/jpeg';

/** URL of one bundled asset, following the renderer's base-path convention. */
export function pjsekaiBackgroundAssetUrl(basePath: string, name: (typeof PJSEKAI_BACKGROUND_ASSETS)[number]): string {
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
 * Cache key for the generated background: empty when inactive. A change of jacket
 * or of the on/off state makes the resources reload.
 */
export function pjsekaiBackgroundKey(jacket: { name: string; size: number; lastModified: number } | null): string {
  if (!jacket) return '';
  return `${jacket.name}\u0000${jacket.size}\u0000${jacket.lastModified}`;
}
