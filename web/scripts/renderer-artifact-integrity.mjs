import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';

export const RENDERER_ARTIFACT_FILES = [
  'sono_renderer_renderer.js',
  'sono_renderer_renderer.d.ts',
  'sono_renderer_renderer_bg.wasm',
  'sono_renderer_renderer_bg.wasm.d.ts'
];

export const RENDERER_MANIFEST_FILE = 'sono_renderer_renderer.manifest.json';

const textExtensions = new Set(['.rs', '.toml', '.lock', '.json', '.md', '.txt', '.yaml', '.yml']);

function walkFiles(entry) {
  if (!existsSync(entry)) return [];
  const stat = statSync(entry);
  if (stat.isFile()) return [entry];
  return readdirSync(entry, { withFileTypes: true })
    .sort((left, right) => left.name < right.name ? -1 : left.name > right.name ? 1 : 0)
    .flatMap((item) => walkFiles(path.join(entry, item.name)));
}

function canonicalContents(file) {
  const bytes = readFileSync(file);
  if (!textExtensions.has(path.extname(file).toLowerCase())) return bytes;
  return Buffer.from(bytes.toString('utf8').replace(/\r\n?/g, '\n'), 'utf8');
}

// Build-time only. Production validation must remain usable from a standalone
// web/ directory and must not inspect the repository parent.
export function rendererSourceDigest(webRoot) {
  const absoluteWebRoot = path.resolve(webRoot);
  const repositoryRoot = path.resolve(absoluteWebRoot, '..');
  const inputs = [
    path.join(absoluteWebRoot, 'Cargo.toml'),
    path.join(absoluteWebRoot, 'Cargo.lock'),
    path.join(absoluteWebRoot, '.cargo'),
    path.join(absoluteWebRoot, 'crates', 'renderer-core', 'Cargo.toml'),
    path.join(absoluteWebRoot, 'crates', 'renderer-core', 'src'),
    path.join(absoluteWebRoot, 'crates', 'renderer-core', 'resources'),
    path.join(absoluteWebRoot, 'crates', 'renderer-wasm', 'Cargo.toml'),
    path.join(absoluteWebRoot, 'crates', 'renderer-wasm', 'src'),
    path.join(repositoryRoot, '.cargo'),
    path.join(repositoryRoot, 'src'),
    path.join(repositoryRoot, 'rust-toolchain'),
    path.join(repositoryRoot, 'rust-toolchain.toml'),
    path.join(absoluteWebRoot, 'rust-toolchain'),
    path.join(absoluteWebRoot, 'rust-toolchain.toml')
  ];
  const files = [...new Set(inputs.flatMap(walkFiles))].sort((left, right) => left < right ? -1 : left > right ? 1 : 0);
  if (files.length === 0) throw new Error('Could not find Rust source inputs for the renderer artifact manifest.');

  const hash = createHash('sha256');
  for (const file of files) {
    const relativePath = path.relative(repositoryRoot, file).split(path.sep).join('/');
    hash.update(relativePath);
    hash.update('\0');
    hash.update(canonicalContents(file));
    hash.update('\0');
  }
  return hash.digest('hex');
}

export function sha256File(file) {
  return createHash('sha256').update(readFileSync(file)).digest('hex');
}

export function rendererSessionInterfaceDigest(webRoot) {
  const worker = readFileSync(path.join(webRoot, 'src/lib/renderer/renderer.worker.ts'), 'utf8');
  const contract = worker.match(/type RendererSession\s*=\s*\{([\s\S]*?)\n\};/)?.[1];
  if (!contract) throw new Error('Could not find RendererSession interface for the artifact manifest.');
  return createHash('sha256').update(contract.replace(/\r\n?/g, '\n').trim()).digest('hex');
}

export function expectedWasmBindgenVersion(webRoot) {
  const lock = readFileSync(path.join(webRoot, 'Cargo.lock'), 'utf8');
  const versions = [...lock.matchAll(/\[\[package\]\]\s+name = "wasm-bindgen"\s+version = "([^"]+)"/g)]
    .map((match) => match[1]);
  if (versions.length !== 1) {
    throw new Error(`Expected one wasm-bindgen package version in Cargo.lock, found ${versions.length}.`);
  }
  return versions[0];
}

export function createRendererArtifactManifest(artifactDir, webRoot, bindgenVersion, buildSourceDigest) {
  const expectedVersion = expectedWasmBindgenVersion(webRoot);
  if (bindgenVersion !== expectedVersion) {
    throw new Error(`wasm-bindgen CLI ${bindgenVersion} does not match Cargo.lock version ${expectedVersion}.`);
  }
  if (!/^[a-f0-9]{64}$/.test(buildSourceDigest ?? '')) {
    throw new Error('A valid build-time renderer source digest is required to create the artifact manifest.');
  }
  const artifacts = Object.fromEntries(RENDERER_ARTIFACT_FILES.map((name) => [
    name,
    sha256File(path.join(artifactDir, name))
  ]));
  return {
    formatVersion: 2,
    crate: 'renderer-wasm',
    bindgenVersion,
    buildSourceDigest,
    rendererSessionInterfaceDigest: rendererSessionInterfaceDigest(webRoot),
    artifacts
  };
}

export function validateRendererArtifactManifest(artifactDir, webRoot) {
  const manifestPath = path.join(artifactDir, RENDERER_MANIFEST_FILE);
  if (!existsSync(manifestPath)) {
    throw new Error(`Missing ${manifestPath}. Supply the matching CI renderer-WASM artifact or run npm run build:full on a Rust toolchain host.`);
  }

  let manifest;
  try {
    manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
  } catch (error) {
    throw new Error(`Renderer artifact manifest is invalid JSON: ${manifestPath}`, { cause: error });
  }
  if (manifest.formatVersion !== 2 || manifest.crate !== 'renderer-wasm') {
    throw new Error(`Unsupported renderer artifact manifest at ${manifestPath}; regenerate the WASM artifact set.`);
  }

  if (!/^[a-f0-9]{64}$/.test(manifest.buildSourceDigest ?? '')) {
    throw new Error(`Renderer artifact manifest has no valid build provenance digest: ${manifestPath}`);
  }
  const expectedVersion = expectedWasmBindgenVersion(webRoot);
  if (manifest.bindgenVersion !== expectedVersion) {
    throw new Error(`Renderer artifact was generated by wasm-bindgen ${manifest.bindgenVersion}; Cargo.lock requires ${expectedVersion}.`);
  }
  if (manifest.rendererSessionInterfaceDigest !== rendererSessionInterfaceDigest(webRoot)) {
    throw new Error('Renderer artifacts were generated for a different RendererSession frontend interface. Install the CI artifact from this commit or run npm run build:full.');
  }

  for (const name of RENDERER_ARTIFACT_FILES) {
    const file = path.join(artifactDir, name);
    if (!existsSync(file)) throw new Error(`Renderer artifact is incomplete: ${file}`);
    const expectedHash = manifest.artifacts?.[name];
    const actualHash = sha256File(file);
    if (!expectedHash || actualHash !== expectedHash) {
      throw new Error(`Renderer artifact ${name} does not match its integrity manifest. Install the complete matching artifact set.`);
    }
  }
  return manifest;
}
