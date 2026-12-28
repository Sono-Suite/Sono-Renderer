/**
 * Lists the items a user-chosen SCP resource archive contains, and resolves the
 * per-category choice (skin, background, effects, particles) used for preview and
 * export. Only the ZIP central directory is read; no member is decompressed.
 *
 * Layout matches `manifest()` in web/crates/renderer-core/src/browser_formats.rs:
 * an item named `<name>` lives at `sonolus/<category>/<name>`.
 */

export const RESOURCE_CATEGORIES = ['skins', 'backgrounds', 'effects', 'particles'] as const;
export type ResourceCategory = (typeof RESOURCE_CATEGORIES)[number];

/** Choice meaning "load nothing for this category". Only optional categories accept it. */
export const RESOURCE_NONE = 'none';

/** Skin choice meaning "use the built-in Next SEKAI skin instead of one from the archive". */
export const RESOURCE_BUILTIN = 'builtin';

/**
 * Choice meaning "load this category's engine default from the bundled Next SEKAI defaults archive".
 * The NUL prefix cannot occur in an archive item name, so it never collides with an item. Matches
 * `BUNDLED_CHOICE` in web/crates/renderer-core/src/browser_formats.rs.
 */
export const RESOURCE_NEXT_SEKAI_DEFAULT = '\u0000next-sekai-default';

/** Categories where "None" is a valid choice. The skin is always required. */
export const OPTIONAL_RESOURCE_CATEGORIES: readonly ResourceCategory[] = ['backgrounds', 'effects', 'particles'];

export type ResourceCatalog = Record<ResourceCategory, string[]> & {
  /** True when the loaded engine has a built-in skin, so the archive need not supply one. */
  builtinSkin?: boolean;
  /** True when the bundled engine is loaded, so categories may be taken from the bundled Next SEKAI defaults. */
  bundledDefaults?: boolean;
};
/** One item name, or `RESOURCE_NONE`; `null` means the user still has to choose. */
export type ResourceSelection = Record<ResourceCategory, string | null>;
/** Engine metadata default names, keyed by category. Absent keys mean the engine declares none. */
export type EngineResourceDefaults = Partial<Record<ResourceCategory, string>>;
/** Wire form sent to the renderer worker and the wasm session (`""` never appears: null is rejected). */
export type ResourceSelectionWire = { skin: string; background: string; effect: string; particle: string };

/** Entries under a category folder that are index files, not items. */
const NON_ITEM_ENTRIES: ReadonlySet<string> = new Set(['list', 'info']);

/** Plain labels for the category selects. */
export const RESOURCE_LABELS: Record<ResourceCategory, string> = {
  skins: 'Skin',
  backgrounds: 'Background',
  effects: 'Effects',
  particles: 'Particles'
};

const LOCAL_CATEGORY_LABELS: Record<ResourceCategory, string> = {
  skins: 'skin',
  backgrounds: 'background',
  effects: 'effects',
  particles: 'particles'
};

const EOCD_SIGNATURE = 0x06054b50;
const CENTRAL_HEADER_SIGNATURE = 0x02014b50;
const EOCD_MIN_LENGTH = 22;
const MAX_ZIP_COMMENT = 0xffff;
const CENTRAL_HEADER_LENGTH = 46;

/** Names of every entry listed in a ZIP central directory byte range. */
export function zipEntryNamesFromDirectory(directory: Uint8Array, entryCount: number): string[] {
  const view = new DataView(directory.buffer, directory.byteOffset, directory.byteLength);
  const decoder = new TextDecoder('utf-8');
  const names: string[] = [];
  let position = 0;
  for (let index = 0; index < entryCount; index += 1) {
    if (position + CENTRAL_HEADER_LENGTH > directory.byteLength || view.getUint32(position, true) !== CENTRAL_HEADER_SIGNATURE) {
      throw new Error('ZIP central directory is malformed');
    }
    const nameLength = view.getUint16(position + 28, true);
    const extraLength = view.getUint16(position + 30, true);
    const commentLength = view.getUint16(position + 32, true);
    const nameStart = position + CENTRAL_HEADER_LENGTH;
    if (nameStart + nameLength > directory.byteLength) throw new Error('ZIP central directory is malformed');
    names.push(decoder.decode(directory.subarray(nameStart, nameStart + nameLength)));
    position = nameStart + nameLength + extraLength + commentLength;
  }
  return names;
}

/** Offset of the end-of-central-directory record in `tail`, or -1. */
function findEndOfCentralDirectory(tail: Uint8Array): number {
  const view = new DataView(tail.buffer, tail.byteOffset, tail.byteLength);
  for (let offset = tail.byteLength - EOCD_MIN_LENGTH; offset >= 0; offset -= 1) {
    if (view.getUint32(offset, true) !== EOCD_SIGNATURE) continue;
    // A matching comment length confirms the record rather than bytes inside a comment.
    const commentLength = view.getUint16(offset + 20, true);
    if (offset + EOCD_MIN_LENGTH + commentLength === tail.byteLength) return offset;
  }
  return -1;
}

/**
 * Read the entry names of a ZIP file from its directory only. Reads the tail
 * (where the end record lives) and the central directory; member data is never read.
 */
export async function readZipEntryNames(file: Blob): Promise<string[]> {
  const size = file.size;
  const tailLength = Math.min(size, EOCD_MIN_LENGTH + MAX_ZIP_COMMENT);
  const tail = new Uint8Array(await file.slice(size - tailLength, size).arrayBuffer());
  const eocd = findEndOfCentralDirectory(tail);
  if (eocd < 0) throw new Error('the file is not a ZIP archive');
  const view = new DataView(tail.buffer, tail.byteOffset, tail.byteLength);
  const entryCount = view.getUint16(eocd + 10, true);
  const directorySize = view.getUint32(eocd + 12, true);
  const directoryOffset = view.getUint32(eocd + 16, true);
  if (entryCount === 0xffff || directorySize === 0xffffffff || directoryOffset === 0xffffffff) {
    throw new Error('ZIP64 resource archives are not supported');
  }
  if (directoryOffset + directorySize > size) throw new Error('the ZIP directory lies outside the file');
  const directory = new Uint8Array(await file.slice(directoryOffset, directoryOffset + directorySize).arrayBuffer());
  return zipEntryNamesFromDirectory(directory, entryCount);
}

/** Group archive entry names into per-category item names, sorted and de-duplicated. */
export function resourceCatalogFromEntryNames(names: readonly string[]): ResourceCatalog {
  const catalog = {} as ResourceCatalog;
  for (const category of RESOURCE_CATEGORIES) {
    const prefix = `sonolus/${category}/`;
    const items = new Set<string>();
    for (const name of names) {
      if (!name.startsWith(prefix)) continue;
      const item = name.slice(prefix.length);
      if (!item || item.includes('/') || NON_ITEM_ENTRIES.has(item)) continue;
      items.add(item);
    }
    catalog[category] = [...items].sort();
  }
  return catalog;
}

/** Read the item catalog of a resource archive picked by the user. */
export async function readResourceCatalog(file: Blob): Promise<ResourceCatalog> {
  return resourceCatalogFromEntryNames(await readZipEntryNames(file));
}

function isValidChoice(category: ResourceCategory, value: string, catalog: ResourceCatalog): boolean {
  if (category === 'skins' && value === RESOURCE_BUILTIN) return catalog.builtinSkin === true;
  if (value === RESOURCE_NONE) return OPTIONAL_RESOURCE_CATEGORIES.includes(category);
  if (value === RESOURCE_NEXT_SEKAI_DEFAULT) return category !== 'skins' && catalog.bundledDefaults === true;
  return catalog[category].includes(value);
}

/**
 * Choose a value for each category. A previous valid choice is kept. Otherwise the
 * engine default is preselected when the archive has it, then the only item when
 * there is exactly one. A category with no items is "None" for optional categories
 * and unset for the skin. Anything else stays `null` (the user must choose).
 */
export function resolveResourceSelection(
  catalog: ResourceCatalog,
  defaults: EngineResourceDefaults,
  previous?: Partial<ResourceSelection> | null
): ResourceSelection {
  const selection = {} as ResourceSelection;
  for (const category of RESOURCE_CATEGORIES) {
    const items = catalog[category];
    const kept = previous?.[category];
    const engineDefault = defaults[category];
    if (kept && isValidChoice(category, kept, catalog)) {
      selection[category] = kept;
    } else if (engineDefault && items.includes(engineDefault)) {
      selection[category] = engineDefault;
    } else if (items.length === 1) {
      selection[category] = items[0];
    } else if (items.length === 0 && category === 'skins' && catalog.builtinSkin) {
      selection[category] = RESOURCE_BUILTIN;
    } else if (items.length === 0 && OPTIONAL_RESOURCE_CATEGORIES.includes(category)) {
      // With the bundled engine the Next SEKAI default stands in for an empty category; otherwise it is None.
      selection[category] = catalog.bundledDefaults ? RESOURCE_NEXT_SEKAI_DEFAULT : RESOURCE_NONE;
    } else {
      selection[category] = null;
    }
  }
  return selection;
}

/** Plain-language reasons the selection cannot render yet; empty when it is complete and valid. */
export function resourceSelectionProblems(catalog: ResourceCatalog, selection: ResourceSelection): string[] {
  const problems: string[] = [];
  for (const category of RESOURCE_CATEGORIES) {
    const value = selection[category];
    if (value !== null && isValidChoice(category, value, catalog)) continue;
    if (category === 'skins' && catalog.skins.length === 0) {
      problems.push('The resource archive has no skins. Choose a different archive.');
    } else if (category === 'skins') {
      problems.push('Choose a skin from the resource archive.');
    } else {
      problems.push(`Choose a ${LOCAL_CATEGORY_LABELS[category]} from the resource archive, or None.`);
    }
  }
  return problems;
}

/** Stable key for "did the selection change", used to decide when resources reload. */
export function resourceSelectionKey(selection: ResourceSelection): string {
  return RESOURCE_CATEGORIES.map((category) => `${category}=${selection[category] ?? ''}`).join('|');
}

/** Wire values for the renderer. Throws when a choice is still missing so the engine default is never used by accident. */
export function resourceSelectionWire(selection: ResourceSelection): ResourceSelectionWire {
  const missing = RESOURCE_CATEGORIES.filter((category) => selection[category] === null);
  if (missing.length > 0) throw new Error(`Choose a ${missing.map((category) => LOCAL_CATEGORY_LABELS[category]).join(', ')} from the resource archive.`);
  return {
    // The empty name asks the renderer for the engine default, which is the built-in skin.
    skin: selection.skins === RESOURCE_BUILTIN ? '' : (selection.skins ?? ''),
    background: selection.backgrounds ?? '',
    effect: selection.effects ?? '',
    particle: selection.particles ?? ''
  };
}

/** True when any category is taken from the bundled Next SEKAI defaults archive. */
export function selectionUsesBundledDefaults(selection: ResourceSelection): boolean {
  return RESOURCE_CATEGORIES.some((category) => selection[category] === RESOURCE_NEXT_SEKAI_DEFAULT);
}

/**
 * Plain-language notices for every automatic fallback in the selection: a category filled from the Next SEKAI
 * defaults or None because the archive has no items, or the archive's only item because the engine default is
 * missing. A choice the user makes among several items is not a fallback. Derived from the selection, so a
 * kept or edited choice is reported exactly as it is used.
 */
export function resourceFallbackNotices(catalog: ResourceCatalog, defaults: EngineResourceDefaults, selection: ResourceSelection): string[] {
  const notices: string[] = [];
  for (const category of RESOURCE_CATEGORIES) {
    const value = selection[category];
    const items = catalog[category];
    const label = LOCAL_CATEGORY_LABELS[category];
    const title = RESOURCE_LABELS[category];
    if (value === null) continue;
    if (category === 'skins' && value === RESOURCE_BUILTIN && items.length === 0) {
      notices.push(`${title}: the archive has no skins, so the Next SEKAI default skin is used.`);
    } else if (value === RESOURCE_NEXT_SEKAI_DEFAULT && items.length === 0) {
      notices.push(`${title}: the archive has no ${label} items, so the Next SEKAI default is used.`);
    } else if (value === RESOURCE_NONE && items.length === 0) {
      notices.push(`${title}: the archive has no ${label} items, so None is used.`);
    } else if (items.length === 1 && value === items[0] && !(defaults[category] && items.includes(defaults[category]))) {
      notices.push(`${title}: the archive's only ${label} item, "${value}", is used because the engine default is missing.`);
    }
  }
  return notices;
}
