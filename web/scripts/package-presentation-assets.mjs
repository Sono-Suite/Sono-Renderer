import { createHash } from 'node:crypto';
import { mkdir, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { unzipSync, zipSync } from 'fflate';
import { REPRODUCIBLE_ZIP_MTIME } from './reproducible-zip.mjs';

const webRoot = resolve(fileURLToPath(new URL('../', import.meta.url)));
const repositoryRoot = resolve(webRoot, '..');
const sourcePath = resolve(process.argv[2] ?? resolve(repositoryRoot, 'third_party/next-sekai-ui-pack/source.zip'));
const expectedSourceSha256 = process.argv[3];
const outputDirectory = resolve(process.argv[4] ?? resolve(webRoot, 'static/presentation'));
const manifestPath = resolve(outputDirectory, 'manifest.json');
const termsPath = resolve(repositoryRoot, 'PROSEKA_FAITHFUL_ASSET_TERMS.md');
if (!/^[a-f0-9]{64}$/.test(expectedSourceSha256 ?? '')) {
  throw new Error('Pass the reviewed source archive SHA-256 explicitly as the second argument.');
}
const sourceRelative = relative(repositoryRoot, sourcePath);
if (sourceRelative === '..' || sourceRelative.startsWith(`..${sep}`) || resolve(sourcePath) === repositoryRoot) {
  throw new Error('The pinned source archive must be inside the repository.');
}

const sourceBytes = await readFile(sourcePath);
const sourceSha256 = createHash('sha256').update(sourceBytes).digest('hex');
if (sourceSha256 !== expectedSourceSha256) {
  throw new Error(`Source archive SHA-256 mismatch: expected ${expectedSourceSha256}, got ${sourceSha256}.`);
}
const termsBytes = Buffer.from((await readFile(termsPath, 'utf8')).replace(/\r\n/g, '\n'), 'utf8');
const termsSha256 = createHash('sha256').update(termsBytes).digest('hex');
const manifest = JSON.parse(await readFile(manifestPath, 'utf8'));
const sourceFiles = unzipSync(sourceBytes);
if (Object.keys(sourceFiles).length !== manifest.source_archive_entries) {
  throw new Error(`Source archive entry count mismatch: expected ${manifest.source_archive_entries}, got ${Object.keys(sourceFiles).length}.`);
}
for (const name of Object.keys(sourceFiles)) {
  const normalized = name.endsWith('/') ? name.slice(0, -1) : name;
  const parts = normalized.split('/');
  if (name.includes('\\') || name.startsWith('/') || parts.some((part) => !part || part === '.' || part === '..') || parts[0] !== 'assets') {
    throw new Error(`Unsafe or unexpected presentation archive entry: ${name}`);
  }
}
if (!sourceFiles['assets/presentation-pack.json'] || !sourceFiles['assets/default.json']) {
  throw new Error('Pinned source archive lacks the presentation manifest or default profile.');
}
if (sourceFiles[manifest.asset_terms_entry]) {
  throw new Error(`Source archive already contains ${manifest.asset_terms_entry}; review the upstream asset terms before packaging.`);
}

const packageManifest = JSON.parse(new TextDecoder().decode(sourceFiles['assets/presentation-pack.json']));
if (
  packageManifest.format !== manifest.contents.format ||
  packageManifest.schema_version !== manifest.contents.schema_version ||
  packageManifest.id !== manifest.id ||
  packageManifest.assets?.length !== manifest.contents.assets
) throw new Error('Pinned source archive identity differs from the reviewed manifest.');

const packagedFiles = { ...sourceFiles, [manifest.asset_terms_entry]: new Uint8Array(termsBytes) };
const packagedArchive = zipSync(packagedFiles, { level: 6, mtime: REPRODUCIBLE_ZIP_MTIME });
const archiveSha256 = createHash('sha256').update(packagedArchive).digest('hex');
const archiveName = `next-sekai-ui-pack-${archiveSha256.slice(0, 12)}.zip`;
const archivePath = resolve(outputDirectory, archiveName);
const previousArchiveName = manifest.archive;
if (previousArchiveName !== archiveName) {
  try {
    const existing = await readFile(archivePath);
    if (createHash('sha256').update(existing).digest('hex') !== archiveSha256) {
      throw new Error(`Refusing to overwrite a different archive at ${archivePath}.`);
    }
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
    await writeFile(archivePath, packagedArchive, { flag: 'wx' });
  }
} else {
  const existing = await readFile(archivePath);
  if (createHash('sha256').update(existing).digest('hex') !== archiveSha256) {
    throw new Error(`Current pinned archive differs from deterministic output: ${archivePath}.`);
  }
}

const updatedManifest = {
  ...manifest,
  source_archive: sourceRelative.split(sep).join('/'),
  source_archive_sha256: sourceSha256,
  source_archive_entries: Object.keys(sourceFiles).length,
  archive: archiveName,
  archive_bytes: packagedArchive.byteLength,
  archive_sha256: archiveSha256,
  asset_terms_sha256: termsSha256,
  contents: { ...manifest.contents, archive_entries: Object.keys(packagedFiles).length },
};
await mkdir(outputDirectory, { recursive: true });
const temporaryManifest = `${manifestPath}.${process.pid}.tmp`;
await writeFile(temporaryManifest, `${JSON.stringify(updatedManifest, null, 2)}\n`, { flag: 'wx' });
await rename(temporaryManifest, manifestPath);

if (previousArchiveName !== archiveName) {
  const previousPath = resolve(outputDirectory, previousArchiveName);
  const previousRelative = relative(outputDirectory, previousPath);
  if (previousRelative === '..' || previousRelative.startsWith(`..${sep}`)) {
    throw new Error('Previous archive path escaped its presentation directory.');
  }
  try {
    const previousBytes = await readFile(previousPath);
    const previousSha256 = createHash('sha256').update(previousBytes).digest('hex');
    if (previousSha256 === manifest.archive_sha256 && previousBytes.byteLength === manifest.archive_bytes) {
      await rm(previousPath);
    } else {
      throw new Error(`Manifest was updated, but refusing to remove unverified previous archive ${previousPath}.`);
    }
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
}
console.log(`Packaged ${archiveName}: ${packagedArchive.byteLength} bytes, SHA-256 ${archiveSha256}; source ${sourceSha256}; asset terms ${termsSha256}.`);
