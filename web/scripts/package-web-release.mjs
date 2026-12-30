import { createHash } from 'node:crypto';
import { mkdir, readFile, readdir, stat, writeFile } from 'node:fs/promises';
import { resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { zipSync } from 'fflate';
import { REPRODUCIBLE_ZIP_MTIME } from './reproducible-zip.mjs';

const webRoot = resolve(fileURLToPath(new URL('../', import.meta.url)));
const repositoryRoot = resolve(webRoot, '..');
const tag = process.argv[2] ?? process.env.SONO_RELEASE_TAG;
const match = /^v(\d+\.\d+\.\d+)(?:-((?:preview|alpha|beta|rc)\.[0-9]+))?$/.exec(tag ?? '');
if (!match) throw new Error('Expected a stable tag or versioned prerelease tag such as v1.2.3-preview.1.');
const version = match[1];
const channel = match[2] ? 'preview' : 'stable';
const outputDirectory = resolve(process.argv[3] ?? resolve(repositoryRoot, 'target/distribution/web'));
const buildDirectory = resolve(webRoot, 'build');
const presentationManifest = JSON.parse(await readFile(resolve(buildDirectory, 'presentation/manifest.json'), 'utf8'));
const packageName = `Sono-Renderer-${version}-web-node.zip`;
const archivePath = resolve(outputDirectory, packageName);
const checksumPath = `${archivePath}.sha256`;
const manifestPath = resolve(outputDirectory, `Sono-Renderer-${version}-web-release-manifest.json`);
const buildManifestPath = 'build-manifest.json';

for (const path of [archivePath, checksumPath, manifestPath]) {
  try {
    await stat(path);
    throw new Error(`Refusing to overwrite existing release output: ${path}`);
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
}
for (const required of [
  'index.html',
  'service.json',
  'nse/manifest.json',
  'nse/next-sekai-engine.zip',
  'nse/next-sekai-skin.scp',
  'nse/next-sekai-skin-manifest.json',
  'presentation/manifest.json',
  `presentation/${presentationManifest.archive}`,
  `presentation/${presentationManifest.asset_terms_file}`,
  'renderer-wasm/sono_renderer_renderer_bg.wasm',
  'renderer-wasm/sono_renderer_renderer.js',
  'renderer-wasm/sono_renderer_renderer.manifest.json',
]) {
  try {
    await stat(resolve(buildDirectory, required));
  } catch {
    throw new Error(`Production web build is incomplete; missing build/${required}.`);
  }
}

const entries = {};
async function addTree(directory, archivePrefix) {
  for (const item of (await readdir(directory, { withFileTypes: true })).sort((a, b) => a.name.localeCompare(b.name))) {
    const source = resolve(directory, item.name);
    const archiveName = `${archivePrefix}/${item.name}`;
    if (item.isSymbolicLink()) throw new Error(`Release packaging does not allow symlinks: ${source}`);
    if (item.isDirectory()) await addTree(source, archiveName);
    else if (item.isFile()) entries[archiveName] = new Uint8Array(await readFile(source));
  }
}
await addTree(buildDirectory, 'build');
entries['server.js'] = new Uint8Array(await readFile(resolve(webRoot, 'server.js')));
entries['package.json'] = new TextEncoder().encode(`${JSON.stringify({
  name: 'sono-renderer-web-release',
  version,
  private: true,
  type: 'module',
  engines: { node: '>=22.17.0' },
  scripts: { start: 'node server.js' },
}, null, 2)}\n`);
entries['LICENSE'] = new Uint8Array(await readFile(resolve(repositoryRoot, 'LICENSE')));
entries['LICENSE-EXCEPTIONS.md'] = new Uint8Array(await readFile(resolve(repositoryRoot, 'LICENSE-EXCEPTIONS.md')));
entries['ASSET_LICENSES.md'] = new Uint8Array(await readFile(resolve(repositoryRoot, 'ASSET_LICENSES.md')));
// Licence of the opt-in background images served from build/pjsekai-background/.
entries['THIRD_PARTY_LICENSES/pjsekai-background-GPL-3.0.txt'] = new Uint8Array(await readFile(resolve(repositoryRoot, 'third_party_licenses/pjsekai-background-GPL-3.0.txt')));

const packageLock = JSON.parse(await readFile(resolve(webRoot, 'package-lock.json'), 'utf8'));
const licenseLines = [
  '# Third-party notices',
  '',
  'The web production bundle includes dependencies recorded in `package-lock.json` from the source distribution.',
  'The Node deployment server itself uses only Node.js built-in modules. Package license files discovered in the locked',
  'dependency installation are preserved under `THIRD_PARTY_LICENSES/` in this archive.',
  '',
  '| Package | Version | Declared license |',
  '|---|---:|---|',
];
const lockPackages = Object.entries(packageLock.packages ?? {})
  .filter(([key]) => key.startsWith('node_modules/'))
  .sort(([a], [b]) => a.localeCompare(b));
let copiedLicenseCount = 0;
for (const [lockPath, metadata] of lockPackages) {
  const installedPath = resolve(webRoot, lockPath);
  if (!installedPath.startsWith(`${resolve(webRoot)}${sep}`)) throw new Error(`Invalid package-lock path ${lockPath}.`);
  let installedFiles;
  try {
    installedFiles = await readdir(installedPath, { withFileTypes: true });
  } catch {
    continue;
  }
  const packageName = metadata.name ?? lockPath.slice('node_modules/'.length);
  const license = typeof metadata.license === 'string'
    ? metadata.license.replaceAll('|', '\\|')
    : 'Not declared in package metadata';
  licenseLines.push(`| \`${packageName}\` | ${metadata.version ?? 'unknown'} | ${license} |`);
  for (const file of installedFiles.filter((entry) => entry.isFile() && /^(license|copying|notice)([._-].*)?$/i.test(entry.name)).sort((a, b) => a.name.localeCompare(b.name))) {
    const name = `THIRD_PARTY_LICENSES/${packageName}/${file.name}`;
    entries[name] = new Uint8Array(await readFile(resolve(installedPath, file.name)));
    copiedLicenseCount += 1;
  }
}
if (!copiedLicenseCount) throw new Error('No third-party license texts were found in the locked npm installation.');
licenseLines.push(
  '',
  '## Bundled presentation assets',
  '',
  'The presentation pack is separately licensed and is not covered by the license for project-owned Sono-Renderer material. Its archive includes `assets/PROSEKA_FAITHFUL_ASSET_TERMS.md`; the pinned archive hash and attribution are in `build/presentation/manifest.json`.',
  'Do not infer exclusive ownership, or additional downstream redistribution, modification, or sublicensing rights. See `ASSET_LICENSES.md` for the component boundaries. The AGPL-3.0 Sono-Overlay test fixture is excluded from this release.',
);
entries['THIRD_PARTY_NOTICES.md'] = new TextEncoder().encode(`${licenseLines.join('\n')}\n`);
entries['README-WEB.txt'] = new TextEncoder().encode(
  `Sono-Renderer ${version} standalone web release\n\n` +
  'Requirements: Node.js 22.17.0 or newer. Rust, Cargo, wasm-bindgen, npm, and the source repository are not required at runtime.\n\n' +
  'Extract this archive, open a terminal in the extracted directory, and run: npm start\n' +
  'The server listens on 0.0.0.0:3000 by default. Set PORT and HOST to change the listener.\n' +
  'The pinned Next SEKAI engine, official Next SEKAI Skin, and pinned presentation pack are included for offline availability.\n' +
  'Server browsing, user package acquisition, remote MV URLs, and media downloads still need network access.\n' +
  'The included build/ tree is the production SvelteKit static application. See LICENSE and THIRD_PARTY_NOTICES.md.\n',
);

const commit = process.env.SONO_RENDERER_GIT_COMMIT || process.env.GITHUB_SHA || 'unknown';
const fileRecords = Object.entries(entries)
  .sort(([a], [b]) => a.localeCompare(b))
  .map(([path, bytes]) => ({
    path,
    bytes: bytes.byteLength,
    sha256: createHash('sha256').update(bytes).digest('hex'),
  }));
const buildManifest = {
  schema_version: 1,
  product: 'Sono-Renderer',
  version,
  release_tag: tag,
  channel,
  commit,
  target: 'web-static-node',
  runtime: 'Node.js >=22.17.0; Node built-ins only',
  nse: {
    engine_manifest: 'build/nse/manifest.json',
    skin_manifest: 'build/nse/next-sekai-skin-manifest.json',
  },
  presentation: {
    manifest: 'build/presentation/manifest.json',
    archive: `build/presentation/${presentationManifest.archive}`,
  },
  files: fileRecords,
};
entries[buildManifestPath] = new TextEncoder().encode(`${JSON.stringify(buildManifest, null, 2)}\n`);
const archive = zipSync(entries, { level: 6, mtime: REPRODUCIBLE_ZIP_MTIME });
const archiveSha256 = createHash('sha256').update(archive).digest('hex');
const outerManifest = {
  ...buildManifest,
  archive: packageName,
  archive_bytes: archive.byteLength,
  archive_sha256: archiveSha256,
  files: [...fileRecords, {
    path: buildManifestPath,
    bytes: entries[buildManifestPath].byteLength,
    sha256: createHash('sha256').update(entries[buildManifestPath]).digest('hex'),
  }],
};

await mkdir(outputDirectory, { recursive: true });
await Promise.all([
  writeFile(archivePath, archive, { flag: 'wx' }),
  writeFile(checksumPath, `${archiveSha256}  ${packageName}\n`, { flag: 'wx' }),
  writeFile(manifestPath, `${JSON.stringify(outerManifest, null, 2)}\n`, { flag: 'wx' }),
]);
console.log(`Packaged ${archivePath} (${archive.byteLength} bytes; SHA-256 ${archiveSha256}; ${Object.keys(entries).length} files).`);
