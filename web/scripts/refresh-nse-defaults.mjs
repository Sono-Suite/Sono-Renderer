import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { unzipSync, zipSync } from 'fflate';
import { REPRODUCIBLE_ZIP_MTIME } from './reproducible-zip.mjs';

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const webDirectory = resolve(scriptDirectory, '..');
const repoDirectory = resolve(webDirectory, '..');
const lockFile = resolve(scriptDirectory, 'nse-defaults-lock.json');
const lock = JSON.parse(await readFile(lockFile, 'utf8'));
const outputFile = resolve(webDirectory, 'static/nse/next-sekai-defaults.scp');
const manifestFile = resolve(webDirectory, 'static/nse/next-sekai-defaults-manifest.json');
const desktopOutputFile = resolve(repoDirectory, 'assets/nse/next-sekai-defaults.scp');
const desktopManifestFile = resolve(repoDirectory, 'assets/nse/next-sekai-defaults-manifest.json');

const args = new Set(process.argv.slice(2));
const verifyOnly = args.has('--verify');
const verifyAll = args.has('--all');
const allowMetadataDrift = args.has('--update-metadata');

function verifyItemIdentity(spec, item, sourceLabel) {
  if (
    item.name !== spec.name ||
    item.version !== spec.version ||
    item.title !== spec.title ||
    item.author !== spec.author
  ) {
    throw new Error(
      `${sourceLabel}: ${spec.kind}/${spec.name} differs from the pinned identity (name/version/title/author). ` +
      'Update nse-defaults-lock.json after reviewing the new release.',
    );
  }
  for (const [role, expectedSha1] of Object.entries(spec.hashes)) {
    const actualSha1 = item[role]?.hash;
    if (actualSha1 !== expectedSha1) {
      throw new Error(
        `${sourceLabel}: ${spec.kind}/${spec.name} ${role} hash mismatch ` +
        `(expected ${expectedSha1}, actual ${actualSha1}).`,
      );
    }
  }
}

async function verifyOfflineArchive(scpPath, manifestPath, label) {
  const [archive, manifestText] = await Promise.all([
    readFile(scpPath),
    readFile(manifestPath, 'utf8'),
  ]);
  const manifest = JSON.parse(manifestText);
  const archiveSha256 = createHash('sha256').update(archive).digest('hex');
  if (!lock.archive_sha256) {
    throw new Error(`${label}: nse-defaults-lock.json is missing archive_sha256.`);
  }
  if (archiveSha256 !== lock.archive_sha256 || manifest.archive_sha256 !== lock.archive_sha256) {
    throw new Error(
      `${label}: archive SHA-256 mismatch ` +
      `(lock ${lock.archive_sha256}, archive ${archiveSha256}, manifest ${manifest.archive_sha256}).`,
    );
  }
  if (manifest.archive_bytes !== archive.byteLength) {
    throw new Error(
      `${label}: archive size mismatch (manifest ${manifest.archive_bytes}, actual ${archive.byteLength}).`,
    );
  }
  if (!Array.isArray(manifest.official_items) || manifest.official_items.length !== lock.items.length) {
    throw new Error(`${label}: manifest official_items count does not match nse-defaults-lock.json.`);
  }

  const entries = unzipSync(new Uint8Array(archive));
  for (const spec of lock.items) {
    const manifestItem = manifest.official_items.find(
      (entry) => entry.kind === spec.kind && entry.name === spec.name,
    );
    if (
      !manifestItem ||
      manifestItem.version !== spec.version ||
      manifestItem.title !== spec.title ||
      manifestItem.author !== spec.author
    ) {
      throw new Error(`${label}: manifest metadata for ${spec.kind}/${spec.name} does not match nse-defaults-lock.json.`);
    }
    const manifestHashes = manifest.upstream_content_sha1?.[spec.kind];
    for (const [role, expectedSha1] of Object.entries(spec.hashes)) {
      if (manifestHashes?.[role] !== expectedSha1) {
        throw new Error(`${label}: manifest hash for ${spec.kind}.${role} does not match nse-defaults-lock.json.`);
      }
    }

    const itemEntryName = `sonolus/${spec.kind}/${spec.name}`;
    const itemBytes = entries[itemEntryName];
    if (!itemBytes) {
      throw new Error(`${label}: archive is missing ${itemEntryName}.`);
    }
    const parsed = JSON.parse(new TextDecoder().decode(itemBytes));
    verifyItemIdentity(spec, parsed.item ?? parsed, `${label} (${itemEntryName})`);

    for (const [role, expectedSha1] of Object.entries(spec.hashes)) {
      const entryName = `sonolus/repository/${expectedSha1}`;
      const bytes = entries[entryName];
      if (!bytes) {
        throw new Error(`${label}: archive is missing ${spec.kind} ${role} blob ${entryName}.`);
      }
      const actualSha1 = createHash('sha1').update(bytes).digest('hex');
      if (actualSha1 !== expectedSha1) {
        throw new Error(
          `${label}: ${spec.kind} ${role} SHA-1 mismatch (expected ${expectedSha1}, actual ${actualSha1}).`,
        );
      }
    }
  }

  const summary = lock.items.map((item) => `${item.kind}/${item.name}@v${item.version}`).join(', ');
  console.log(
    `Verified offline ${label} NSE defaults (${summary}): ` +
    `${archive.byteLength} bytes, SHA-256 ${archiveSha256}.`,
  );
}

if (verifyOnly) {
  await verifyOfflineArchive(outputFile, manifestFile, 'web');
  if (verifyAll) {
    await verifyOfflineArchive(desktopOutputFile, desktopManifestFile, 'desktop');
  }
  process.exit(0);
}

const archiveEntries = {};
const officialItems = [];
const upstreamContentSha1 = {};

for (const spec of lock.items) {
  const response = await fetch(spec.source, { headers: { accept: 'application/json' } });
  if (!response.ok) {
    throw new Error(`Official Next SEKAI ${spec.kind} API returned HTTP ${response.status}.`);
  }
  const responseBody = await response.json();
  const item = responseBody.item ?? responseBody;
  verifyItemIdentity(spec, item, 'Live API');

  const normalizedItem = structuredClone(item);
  upstreamContentSha1[spec.kind] = {};
  for (const [role, expectedSha1] of Object.entries(spec.hashes)) {
    const asset = item[role];
    if (!asset?.url || !asset.hash) {
      throw new Error(`Official ${spec.kind} item is missing its ${role} URL or hash.`);
    }
    const assetResponse = await fetch(new URL(asset.url, lock.server));
    if (!assetResponse.ok) {
      throw new Error(`Official ${spec.kind} ${role} request returned HTTP ${assetResponse.status}.`);
    }
    const bytes = new Uint8Array(await assetResponse.arrayBuffer());
    const actualSha1 = createHash('sha1').update(bytes).digest('hex');
    if (actualSha1 !== expectedSha1) {
      throw new Error(
        `Official ${spec.kind} ${role} SHA-1 mismatch: expected ${expectedSha1}, received ${actualSha1}.`,
      );
    }
    archiveEntries[`sonolus/repository/${expectedSha1}`] = bytes;
    normalizedItem[role].url = `/sonolus/repository/${expectedSha1}`;
    upstreamContentSha1[spec.kind][role] = expectedSha1;
  }

  archiveEntries[`sonolus/${spec.kind}/${item.name}`] = new TextEncoder().encode(
    `${JSON.stringify({ item: normalizedItem })}\n`,
  );
  officialItems.push({
    kind: spec.kind,
    name: item.name,
    title: item.title,
    subtitle: item.subtitle,
    author: item.author,
    version: item.version,
    source: spec.source,
  });
}

// Sort entry keys deterministically so the ZIP layout is identical across runs.
const sortedEntries = {};
for (const key of Object.keys(archiveEntries).sort()) {
  sortedEntries[key] = archiveEntries[key];
}

const archive = zipSync(sortedEntries, { level: 6, mtime: REPRODUCIBLE_ZIP_MTIME });
const archiveSha256 = createHash('sha256').update(archive).digest('hex');
if (lock.archive_sha256 && lock.archive_sha256 !== archiveSha256 && !allowMetadataDrift) {
  throw new Error(
    `Defaults archive SHA-256 mismatch: lock has ${lock.archive_sha256}, generated ${archiveSha256}. ` +
    'All immutable upstream blobs and identity fields matched; live API JSON metadata drifted. ' +
    'Use --verify --all for deterministic offline CI checks, or --update-metadata when intentionally refreshing the pinned archive.',
  );
}

const manifest = {
  schema_version: 1,
  bundle: 'Next SEKAI Defaults (effect, particle, background)',
  official_items: officialItems,
  server: lock.server,
  retrieved_on: lock.retrieved_on,
  upstream_content_sha1: upstreamContentSha1,
  archive_sha256: archiveSha256,
  archive_bytes: archive.byteLength,
  contents: Object.fromEntries(Object.entries(sortedEntries).map(([name, bytes]) => [name, bytes.byteLength])),
};

const manifestJson = `${JSON.stringify(manifest, null, 2)}\n`;
await mkdir(dirname(outputFile), { recursive: true });
await mkdir(dirname(desktopOutputFile), { recursive: true });
await Promise.all([
  writeFile(outputFile, archive),
  writeFile(manifestFile, manifestJson),
  writeFile(desktopOutputFile, archive),
  writeFile(desktopManifestFile, manifestJson),
]);

console.log(`Refreshed official NSE defaults: ${archive.byteLength} bytes, SHA-256 ${archiveSha256}.`);
if (!lock.archive_sha256 || lock.archive_sha256 !== archiveSha256) {
  console.warn(`NOTE: Update nse-defaults-lock.json archive_sha256 to ${archiveSha256}.`);
}
