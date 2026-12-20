import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { delimiter, dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { tmpdir } from 'node:os';

const webRoot = fileURLToPath(new URL('../', import.meta.url));
const npmCli = process.env.npm_execpath;
if (!npmCli) throw new Error('Run this check through npm so npm_execpath is available.');

// Keep the isolated tree outside the checkout so neither its parent nor its
// source files can satisfy an accidental build-time lookup.
// GitHub's Windows runners put the checkout on D: and the system temp folder
// on C:. Keep the isolated build outside the checkout, but on RUNNER_TEMP's
// volume so SvelteKit and Vite resolve the copied route manifest consistently.
const isolationRoot = resolve(process.env.RUNNER_TEMP || tmpdir());
const tempRoot = mkdtempSync(join(isolationRoot, 'sono-renderer-web-'));
if (!tempRoot.startsWith(`${isolationRoot}${sep}`)) {
  throw new Error(`Refusing to use standalone test directory outside ${isolationRoot}: ${tempRoot}`);
}
const isolatedWebRoot = join(tempRoot, 'web');
const generatedDirectories = new Set(['.svelte-kit', 'artifacts', 'build', 'dist', 'node_modules', 'target']);

try {
  cpSync(webRoot, isolatedWebRoot, {
    recursive: true,
    filter(source) {
      const relativePath = relative(webRoot, source);
      if (!relativePath) return true;
      return !generatedDirectories.has(relativePath.split(sep)[0]);
    }
  });

  for (const parentOnlyPath of ['src', '.cargo', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain', 'rust-toolchain.toml']) {
    if (existsSync(join(tempRoot, parentOnlyPath))) {
      throw new Error(`Isolated build parent unexpectedly contains repository path ${parentOnlyPath}.`);
    }
  }

  // Build provenance is intentionally not a production freshness gate. Keep
  // the complete generated manifest intact: this test proves npm run build
  // accepts the matching precompiled set without trying to resolve or hash
  // the full-checkout-only sources represented by this digest.
  const manifestPath = join(isolatedWebRoot, 'static/renderer-wasm/sono_renderer_renderer.manifest.json');
  const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
  if (!/^[a-f0-9]{64}$/.test(manifest.buildSourceDigest ?? '')) {
    throw new Error('The source artifact manifest is missing its build-time source digest.');
  }
  const sourceDigest = manifest.buildSourceDigest;

  const env = { ...process.env };
  const originalNodeModules = `${resolve(webRoot, 'node_modules').toLowerCase()}${sep}`;
  const pathKey = Object.keys(env).find((key) => key.toLowerCase() === 'path') ?? 'PATH';
  const filteredPath = (env[pathKey] ?? '')
    .split(delimiter)
    .filter((entry) => !/(?:^|[\\/])\.cargo(?:[\\/]|$)/i.test(entry))
    .filter((entry) => !resolve(entry).toLowerCase().startsWith(originalNodeModules))
    .join(delimiter);
  env[pathKey] = [dirname(process.execPath), filteredPath].filter(Boolean).join(delimiter);

  const runNpm = (args) => {
    const result = spawnSync(process.execPath, [npmCli, ...args], {
      cwd: isolatedWebRoot,
      env,
      stdio: 'inherit',
      windowsHide: true
    });
    if (result.error) throw result.error;
    if (result.status !== 0) {
      throw new Error(`npm ${args.join(' ')} failed in the isolated web copy with exit code ${result.status}.`);
    }
  };

  console.log(`Validating standalone web copy at ${isolatedWebRoot}`);
  console.log('Installing locked Node dependencies in the isolated copy; no parent checkout tools are on PATH.');
  runNpm(['ci']);

  for (const command of ['cargo', 'rustup', 'wasm-bindgen']) {
    const probe = spawnSync(command, ['--version'], {
      cwd: isolatedWebRoot,
      env,
      encoding: 'utf8',
      windowsHide: true
    });
    if (!probe.error || probe.error.code !== 'ENOENT') {
      throw new Error(`${command} is still available on the standalone build PATH.`);
    }
  }

  console.log('Validating Node-only production build with the original build-host source provenance retained.');
  runNpm(['run', 'prepare']);
  runNpm(['run', 'build']);

  const productionManifestPath = join(isolatedWebRoot, 'build/renderer-wasm/sono_renderer_renderer.manifest.json');
  const productionManifest = JSON.parse(readFileSync(productionManifestPath, 'utf8'));
  if (productionManifest.buildSourceDigest !== sourceDigest) {
    throw new Error('The production build changed or dropped build-host provenance while validating standalone artifacts.');
  }
  console.log('Build-host source digest was preserved as provenance; no parent-repository source freshness check ran in production.');
} finally {
  rmSync(tempRoot, { recursive: true, force: true });
}
