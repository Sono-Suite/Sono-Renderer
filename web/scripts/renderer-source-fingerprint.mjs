import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';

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

// Build-time freshness only. The browser renderer compiles the shared
// repository-root runtime, so full-checkout generation also fingerprints its
// parent src/ and .cargo/ inputs. Production validation must not import this
// module: a deployed web/ directory intentionally has no parent repository.
export function rendererSourceDigest(webRoot) {
  const absoluteWebRoot = path.resolve(webRoot);
  const repositoryRoot = path.resolve(absoluteWebRoot, '..');
  const sharedRuntimeSource = path.join(repositoryRoot, 'src', 'runtime.rs');
  if (!existsSync(sharedRuntimeSource)) {
    throw new Error(`Renderer source freshness verification requires a full repository checkout; missing shared source ${sharedRuntimeSource}.`);
  }
  const inputs = [
    path.join(absoluteWebRoot, 'Cargo.toml'),
    path.join(absoluteWebRoot, 'Cargo.lock'),
    path.join(absoluteWebRoot, '.cargo'),
    path.join(absoluteWebRoot, 'crates', 'renderer-core'),
    path.join(absoluteWebRoot, 'crates', 'renderer-wasm'),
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
