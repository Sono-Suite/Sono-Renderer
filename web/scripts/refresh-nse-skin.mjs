import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { zipSync } from 'fflate';
import { REPRODUCIBLE_ZIP_MTIME } from './reproducible-zip.mjs';

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const webDirectory = resolve(scriptDirectory, '..');
const lockFile = resolve(scriptDirectory, 'nse-skin-lock.json');
const lock = JSON.parse(await readFile(lockFile, 'utf8'));
const outputFile = resolve(webDirectory, 'static/nse/next-sekai-skin.scp');
const manifestFile = resolve(webDirectory, 'static/nse/next-sekai-skin-manifest.json');

const response = await fetch(lock.source, { headers: { accept: 'application/json' } });
if (!response.ok) throw new Error(`Official Next SEKAI skin API returned HTTP ${response.status}.`);
const responseBody = await response.json();
const item = responseBody.item ?? responseBody;
if (
  item.name !== lock.name || item.version !== lock.version || item.title !== lock.title ||
  item.author !== lock.author || item.data?.hash !== lock.data_sha1 ||
  item.texture?.hash !== lock.texture_sha1 || item.thumbnail?.hash !== lock.thumbnail_sha1
) {
  throw new Error('The official skin item changed from the pinned identity or content hashes. Update nse-skin-lock.json after reviewing the new stable release.');
}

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
if (lock.archive_sha256 && lock.archive_sha256 !== archiveSha256) {
  throw new Error(`Skin archive SHA-256 mismatch: lock has ${lock.archive_sha256}, generated ${archiveSha256}.`);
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
