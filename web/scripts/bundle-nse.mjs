import { createHash } from 'node:crypto';
import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { zipSync } from 'fflate';
import { REPRODUCIBLE_ZIP_MTIME } from './reproducible-zip.mjs';
import { databaseEngineItem, version as packageVersion } from '@next-sekai/sonolus-next-sekai-engine';
import {
  databaseEngineItem as rushDatabaseEngineItem,
  version as rushPackageVersion,
} from 'sonolus-next-rush-engine';

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const webDirectory = resolve(scriptDirectory, '..');
const packageJson = JSON.parse(await readFile(resolve(webDirectory, 'package.json'), 'utf8'));
const lockedVersion = packageJson.dependencies?.['@next-sekai/sonolus-next-sekai-engine']
  ?? packageJson.devDependencies?.['@next-sekai/sonolus-next-sekai-engine'];
if (!lockedVersion || lockedVersion.startsWith('^') || lockedVersion.startsWith('~') || lockedVersion !== packageVersion) {
  throw new Error(`NSE package must be exactly pinned and match its installed version (lock: ${lockedVersion}, installed: ${packageVersion}).`);
}
if (databaseEngineItem.name !== 'next-sekai' || databaseEngineItem.version !== 13) {
  throw new Error('The installed NSE package has an unrecognized engine identity or Sonolus format version.');
}
const lockedRushVersion = packageJson.dependencies?.['sonolus-next-rush-engine']
  ?? packageJson.devDependencies?.['sonolus-next-rush-engine'];
if (!lockedRushVersion || lockedRushVersion.startsWith('^') || lockedRushVersion.startsWith('~') || lockedRushVersion !== rushPackageVersion) {
  throw new Error(`Next RUSH package must be exactly pinned and match its installed version (lock: ${lockedRushVersion}, installed: ${rushPackageVersion}).`);
}
if (rushDatabaseEngineItem.name !== 'next-rush' || rushDatabaseEngineItem.version !== 13) {
  throw new Error('The installed Next RUSH package has an unrecognized engine identity or Sonolus format version.');
}

const outputArgument = process.argv.indexOf('--output');
const outputFile = outputArgument >= 0
  ? resolve(process.cwd(), process.argv[outputArgument + 1] ?? '')
  : resolve(webDirectory, 'static/nse/next-sekai-engine.zip');
const checkOnly = process.argv.includes('--check');
const manifestFile = resolve(dirname(outputFile), 'manifest.json');
const skinLock = JSON.parse(await readFile(resolve(scriptDirectory, 'nse-skin-lock.json'), 'utf8'));
const skinArchiveFile = resolve(webDirectory, 'static/nse/next-sekai-skin.scp');
const skinManifestFile = resolve(webDirectory, 'static/nse/next-sekai-skin-manifest.json');
const [skinArchive, skinManifestText] = await Promise.all([
  readFile(skinArchiveFile),
  readFile(skinManifestFile, 'utf8'),
]);
const skinManifest = JSON.parse(skinManifestText);
const actualSkinSha256 = createHash('sha256').update(skinArchive).digest('hex');
if (
  actualSkinSha256 !== skinLock.archive_sha256 || skinManifest.archive_sha256 !== skinLock.archive_sha256 ||
  skinManifest.official_item?.name !== skinLock.name || skinManifest.official_item?.version !== skinLock.version ||
  skinManifest.upstream_content_sha1?.data !== skinLock.data_sha1 ||
  skinManifest.upstream_content_sha1?.texture !== skinLock.texture_sha1 ||
  skinManifest.upstream_content_sha1?.thumbnail !== skinLock.thumbnail_sha1
) {
  throw new Error('The bundled NxSk skin archive does not match its official pinned item and SHA-1/SHA-256 records.');
}

const officialResources = {
  skin: { name: 'coconut-next-sekai-1', version: 4 },
  background: { name: 'coconut-next-sekai-1', version: 2 },
  effect: { name: 'coconut-next-sekai-1', version: 5 },
  particle: { name: 'coconut-next-sekai-1', version: 3 },
};
const metadata = {
  ...databaseEngineItem,
  source: 'https://coconut.sonolus.com/next-sekai',
  skin_name: officialResources.skin.name,
  background_name: officialResources.background.name,
  effect_name: officialResources.effect.name,
  particle_name: officialResources.particle.name,
  nse: {
    npm_package: '@next-sekai/sonolus-next-sekai-engine',
    npm_version: packageVersion,
    official_server_item: 'coconut-next-sekai-1',
  },
};

const assetNames = [
  ['EngineConfiguration', '@next-sekai/sonolus-next-sekai-engine/EngineConfiguration'],
  ['EnginePlayData', '@next-sekai/sonolus-next-sekai-engine/EnginePlayData'],
  ['EnginePreviewData', '@next-sekai/sonolus-next-sekai-engine/EnginePreviewData'],
  ['EngineRom', '@next-sekai/sonolus-next-sekai-engine/EngineRom'],
  ['EngineTutorialData', '@next-sekai/sonolus-next-sekai-engine/EngineTutorialData'],
  ['EngineWatchData', '@next-sekai/sonolus-next-sekai-engine/EngineWatchData'],
  ['thumbnail.png', '@next-sekai/sonolus-next-sekai-engine/EngineThumbnail'],
];
const entries = {
  'engine.json': new TextEncoder().encode(`${JSON.stringify(metadata, null, 2)}\n`),
};
for (const [archiveName, packageEntry] of assetNames) {
  const sourceFile = fileURLToPath(import.meta.resolve(packageEntry));
  entries[archiveName] = new Uint8Array(await readFile(sourceFile));
}

const archive = zipSync(entries, {
  level: 6,
  mtime: REPRODUCIBLE_ZIP_MTIME,
});
const archiveSha256 = createHash('sha256').update(archive).digest('hex');

const rushOutputFile = resolve(dirname(outputFile), 'next-rush-engine.zip');
const rushMetadata = {
  ...rushDatabaseEngineItem,
  source: 'https://github.com/UntitledCharts/sonolus-next-rush-engine',
  skin_name: officialResources.skin.name,
  background_name: officialResources.background.name,
  effect_name: officialResources.effect.name,
  particle_name: officialResources.particle.name,
  next_rush: {
    npm_package: 'sonolus-next-rush-engine',
    npm_version: rushPackageVersion,
  },
};
const rushAssetNames = [
  ['EngineConfiguration', 'sonolus-next-rush-engine/EngineConfiguration'],
  ['EnginePlayData', 'sonolus-next-rush-engine/EnginePlayData'],
  ['EnginePreviewData', 'sonolus-next-rush-engine/EnginePreviewData'],
  ['EngineRom', 'sonolus-next-rush-engine/EngineRom'],
  ['EngineTutorialData', 'sonolus-next-rush-engine/EngineTutorialData'],
  ['EngineWatchData', 'sonolus-next-rush-engine/EngineWatchData'],
  ['thumbnail.png', 'sonolus-next-rush-engine/EngineThumbnail'],
];
const rushEntries = {
  'engine.json': new TextEncoder().encode(`${JSON.stringify(rushMetadata, null, 2)}\n`),
};
for (const [archiveName, packageEntry] of rushAssetNames) {
  const sourceFile = fileURLToPath(import.meta.resolve(packageEntry));
  rushEntries[archiveName] = new Uint8Array(await readFile(sourceFile));
}
const rushArchive = zipSync(rushEntries, {
  level: 6,
  mtime: REPRODUCIBLE_ZIP_MTIME,
});
const rushArchiveSha256 = createHash('sha256').update(rushArchive).digest('hex');

const manifest = {
  schema_version: 1,
  engine: 'Next SEKAI',
  engine_npm_package: '@next-sekai/sonolus-next-sekai-engine',
  engine_npm_version: packageVersion,
  sonolus_engine_format_version: databaseEngineItem.version,
  official_engine_item: 'coconut-next-sekai-1',
  official_server: 'https://coconut.sonolus.com/next-sekai',
  official_resource_defaults: officialResources,
  next_sekai_skin: {
    name: skinLock.name,
    item_version: skinLock.version,
    archive_sha256: skinLock.archive_sha256,
  },
  archive_sha256: archiveSha256,
  archive_bytes: archive.byteLength,
  members: Object.fromEntries(Object.entries(entries).map(([name, bytes]) => [name, bytes.byteLength])),
  secondary_engines: [
    {
      engine: 'Next RUSH',
      id: 'next-rush',
      archive: 'next-rush-engine.zip',
      engine_npm_package: 'sonolus-next-rush-engine',
      engine_npm_version: rushPackageVersion,
      sonolus_engine_format_version: rushDatabaseEngineItem.version,
      source: 'https://github.com/UntitledCharts/sonolus-next-rush-engine',
      archive_sha256: rushArchiveSha256,
      archive_bytes: rushArchive.byteLength,
      members: Object.fromEntries(Object.entries(rushEntries).map(([name, bytes]) => [name, bytes.byteLength])),
    },
  ],
};
const manifestBytes = `${JSON.stringify(manifest, null, 2)}\n`;

if (checkOnly) {
  const [existingArchive, existingManifest] = await Promise.all([
    readFile(outputFile),
    readFile(manifestFile, 'utf8'),
  ]);
  const recorded = JSON.parse(existingManifest);
  const existingSha256 = createHash('sha256').update(existingArchive).digest('hex');
  if (existingSha256 !== archiveSha256 || recorded.archive_sha256 !== archiveSha256 || recorded.engine_npm_version !== packageVersion) {
    throw new Error(`Existing NSE bundle is stale or incompatible: expected ${packageVersion} / ${archiveSha256}, found ${recorded.engine_npm_version} / ${existingSha256}.`);
  }
  const existingRush = await readFile(rushOutputFile);
  const existingRushSha256 = createHash('sha256').update(existingRush).digest('hex');
  const recordedRush = recorded.secondary_engines?.find((item) => item.id === 'next-rush');
  if (existingRushSha256 !== rushArchiveSha256 || recordedRush?.archive_sha256 !== rushArchiveSha256 || recordedRush?.engine_npm_version !== rushPackageVersion) {
    throw new Error(`Existing Next RUSH bundle is stale or incompatible: expected ${rushPackageVersion} / ${rushArchiveSha256}, found ${recordedRush?.engine_npm_version} / ${existingRushSha256}.`);
  }
  if (outputFile !== resolve(webDirectory, 'static/nse/next-sekai-engine.zip')) {
    const [desktopSkin, desktopSkinManifestText] = await Promise.all([
      readFile(resolve(dirname(outputFile), 'next-sekai-skin.scp')),
      readFile(resolve(dirname(outputFile), 'next-sekai-skin-manifest.json'), 'utf8'),
    ]);
    const desktopSkinManifest = JSON.parse(desktopSkinManifestText);
    const desktopSkinSha256 = createHash('sha256').update(desktopSkin).digest('hex');
    if (desktopSkinSha256 !== skinLock.archive_sha256 || desktopSkinManifest.archive_sha256 !== skinLock.archive_sha256) {
      throw new Error(`Desktop NxSk bundle is stale or corrupted: expected ${skinLock.archive_sha256}, received ${desktopSkinSha256}.`);
    }
  }
  console.log(`Verified NSE ${packageVersion} bundle ${outputFile} (${archiveSha256}).`);
} else {
  await mkdir(dirname(outputFile), { recursive: true });
  await Promise.all([
    writeFile(outputFile, archive),
    writeFile(rushOutputFile, rushArchive),
    writeFile(manifestFile, manifestBytes),
  ]);
  if (outputFile !== resolve(webDirectory, 'static/nse/next-sekai-engine.zip')) {
    await Promise.all([
      copyFile(skinArchiveFile, resolve(dirname(outputFile), 'next-sekai-skin.scp')),
      copyFile(skinManifestFile, resolve(dirname(outputFile), 'next-sekai-skin-manifest.json')),
    ]);
  }
  console.log(`Bundled NSE ${packageVersion} (${archive.byteLength} B) and Next RUSH ${rushPackageVersion} (${rushArchive.byteLength} B) to ${dirname(outputFile)}.`);
}
