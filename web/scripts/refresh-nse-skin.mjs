import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { unzipSync, zipSync } from 'fflate';
import { REPRODUCIBLE_ZIP_MTIME } from './reproducible-zip.mjs';

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const webDirectory = resolve(scriptDirectory, '..');
const repoDirectory = resolve(webDirectory, '..');
const lockFile = resolve(scriptDirectory, 'nse-skin-lock.json');
const lock = JSON.parse(await readFile(lockFile, 'utf8'));
const outputFile = resolve(webDirectory, 'static/nse/next-sekai-skin.scp');
const manifestFile = resolve(webDirectory, 'static/nse/next-sekai-skin-manifest.json');
const desktopOutputFile = resolve(repoDirectory, 'assets/nse/next-sekai-skin.scp');
const desktopManifestFile = resolve(repoDirectory, 'assets/nse/next-sekai-skin-manifest.json');

const args = new Set(process.argv.slice(2));
const verifyOnly = args.has('--verify');
const verifyAll = args.has('--all');
const allowMetadataDrift = args.has('--update-metadata');

function verifyItemIdentity(item, sourceLabel) {
  if (
    item.name !== lock.name || item.version !== lock.version || item.title !== lock.title ||
    item.author !== lock.author || item.data?.hash !== lock.data_sha1 ||
    item.texture?.hash !== lock.texture_sha1 || item.thumbnail?.hash !== lock.thumbnail_sha1
  ) {
    throw new Error(`${sourceLabel}: skin item differs from the pinned identity or content hashes. Update nse-skin-lock.json after reviewing the new stable release.`);
  }
}

async function verifyOfflineArchive(scpPath, manifestPath, label) {
  const [archive, manifestText] = await Promise.all([
    readFile(scpPath),
    readFile(manifestPath, 'utf8'),
  ]);
  const manifest = JSON.parse(manifestText);
  const archiveSha256 = createHash('sha256').update(archive).digest('hex');
  if (archiveSha256 !== lock.archive_sha256 || manifest.archive_sha256 !== lock.archive_sha256) {
    throw new Error(`${label}: archive SHA-256 mismatch (lock ${lock.archive_sha256}, archive ${archiveSha256}, manifest ${manifest.archive_sha256}).`);
  }
  if (manifest.archive_bytes !== archive.byteLength) {
    throw new Error(`${label}: archive size mismatch (manifest ${manifest.archive_bytes}, actual ${archive.byteLength}).`);
  }
  if (
    manifest.official_item?.name !== lock.name ||
    manifest.official_item?.version !== lock.version ||
    manifest.upstream_content_sha1?.data !== lock.data_sha1 ||
    manifest.upstream_content_sha1?.texture !== lock.texture_sha1 ||
    manifest.upstream_content_sha1?.thumbnail !== lock.thumbnail_sha1
  ) {
    throw new Error(`${label}: manifest metadata does not match nse-skin-lock.json.`);
  }
  const entries = unzipSync(new Uint8Array(archive));
  const itemEntryName = `sonolus/skins/${lock.name}`;
  const itemBytes = entries[itemEntryName];
  if (!itemBytes) {
    throw new Error(`${label}: archive is missing ${itemEntryName}.`);
  }
  const parsed = JSON.parse(new TextDecoder().decode(itemBytes));
  verifyItemIdentity(parsed.item ?? parsed, `${label} (${itemEntryName})`);
  for (const [role, expectedSha1] of [
    ['data', lock.data_sha1],
    ['texture', lock.texture_sha1],
    ['thumbnail', lock.thumbnail_sha1],
  ]) {
    const entryName = `sonolus/repository/${expectedSha1}`;
    const bytes = entries[entryName];
    if (!bytes) {
      throw new Error(`${label}: archive is missing ${role} blob ${entryName}.`);
    }
    const actualSha1 = createHash('sha1').update(bytes).digest('hex');
    if (actualSha1 !== expectedSha1) {
      throw new Error(`${label}: ${role} SHA-1 mismatch (expected ${expectedSha1}, actual ${actualSha1}).`);
    }
  }
  console.log(`Verified offline ${label} NxSk ${lock.name} v${lock.version}: ${archive.byteLength} bytes, SHA-256 ${archiveSha256}.`);
}

if (verifyOnly) {
  await verifyOfflineArchive(outputFile, manifestFile, 'web');
  if (verifyAll) {
    await verifyOfflineArchive(desktopOutputFile, desktopManifestFile, 'desktop');
  }
  process.exit(0);
}

const response = await fetch(lock.source, { headers: { accept: 'application/json' } });
if (!response.ok) throw new Error(`Official Next SEKAI skin API returned HTTP ${response.status}.`);
const responseBody = await response.json();
const item = responseBody.item ?? responseBody;
verifyItemIdentity(item, 'Live API');

const blobs = [
  ['thumbnail', item.thumbnail],
  ['data', item.data],
  ['texture', item.texture],
];
const archiveEntries = {};
const normalizedItem = structuredClone(item);
for (const [role, asset] of blobs) {
  if (!asset?.url || !asset.hash) throw new Error(`Official skin item is missing its ${role} URL or hash.`);
  const assetResponse = await fetch(new URL(asset.url, lock.server));
  if (!assetResponse.ok) throw new Error(`Official skin ${role} request returned HTTP ${assetResponse.status}.`);
  const bytes = new Uint8Array(await assetResponse.arrayBuffer());
  const actualSha1 = createHash('sha1').update(bytes).digest('hex');
  if (actualSha1 !== asset.hash) throw new Error(`Official skin ${role} SHA-1 mismatch: expected ${asset.hash}, received ${actualSha1}.`);
  archiveEntries[`sonolus/repository/${asset.hash}`] = bytes;
  normalizedItem[role].url = `/sonolus/repository/${asset.hash}`;
}
archiveEntries[`sonolus/skins/${item.name}`] = new TextEncoder().encode(`${JSON.stringify({ item: normalizedItem })}\n`);

const archive = zipSync(archiveEntries, { level: 6, mtime: REPRODUCIBLE_ZIP_MTIME });
const archiveSha256 = createHash('sha256').update(archive).digest('hex');
if (lock.archive_sha256 && lock.archive_sha256 !== archiveSha256 && !allowMetadataDrift) {
  throw new Error(
    `Skin archive SHA-256 mismatch: lock has ${lock.archive_sha256}, generated ${archiveSha256}. ` +
    'All 3 immutable upstream blobs (data, texture, thumbnail) and identity fields matched; live API JSON metadata drifted. ' +
    'Use --verify --all for deterministic offline CI checks, or --update-metadata when intentionally refreshing the pinned archive.',
  );
}
const manifest = {
  schema_version: 1,
  skin: 'Next SEKAI Skin (NxSk)',
  official_item: {
    name: item.name,
    title: item.title,
    subtitle: item.subtitle,
    author: item.author,
    version: item.version,
  },
  source: lock.source,
  server: lock.server,
  retrieved_on: lock.retrieved_on,
  upstream_content_sha1: {
    data: lock.data_sha1,
    texture: lock.texture_sha1,
    thumbnail: lock.thumbnail_sha1,
  },
  archive_sha256: archiveSha256,
  archive_bytes: archive.byteLength,
  contents: Object.fromEntries(Object.entries(archiveEntries).map(([name, bytes]) => [name, bytes.byteLength])),
};

await mkdir(dirname(outputFile), { recursive: true });
await Promise.all([
  writeFile(outputFile, archive),
  writeFile(manifestFile, `${JSON.stringify(manifest, null, 2)}\n`),
]);
console.log(`Refreshed official NxSk ${item.name} v${item.version}: ${archive.byteLength} bytes, SHA-256 ${archiveSha256}.`);
if (lock.archive_sha256 && lock.archive_sha256 !== archiveSha256) {
  console.warn(`NOTE: Update nse-skin-lock.json archive_sha256 to ${archiveSha256} and copy the refreshed archive/manifest to assets/nse/.`);
}
