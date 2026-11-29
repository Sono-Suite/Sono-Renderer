import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { validateRendererArtifactManifest } from './renderer-artifact-integrity.mjs';

const webRoot = fileURLToPath(new URL('../', import.meta.url));
const artifactDir = path.resolve(webRoot, process.argv[2] ?? 'static/renderer-wasm');
validateRendererArtifactManifest(artifactDir, webRoot);
const workerSource = readFileSync(path.join(webRoot, 'src/lib/renderer/renderer.worker.ts'), 'utf8');
const interfaceBlock = workerSource.match(/type RendererSession\s*=\s*\{([\s\S]*?)\n\};/)?.[1];
if (!interfaceBlock) throw new Error('Could not find the RendererSession interface in renderer.worker.ts.');

const methodNames = (source) => [...source.matchAll(/^\s*([a-zA-Z_$][\w$]*)\s*\([^\n]*\):\s*[^;]+;/gm)]
  .map((match) => match[1]);
const frontendMethods = methodNames(interfaceBlock);
const signatures = (source) => new Map([...source.matchAll(/^\s*([a-zA-Z_$][\w$]*)\s*\(([^\n]*)\):\s*([^;]+);/gm)]
  .map(([, name, parameters, result]) => {
    const parameterTypes = parameters.trim()
      ? parameters.split(',').map((parameter) => {
        const separator = parameter.indexOf(':');
        if (separator < 0) return parameter.replace(/\s/g, '');
        const parameterName = parameter.slice(0, separator).trim();
        const optional = parameterName.endsWith('?') ? '?' : '';
        return `${optional}${parameter.slice(separator + 1).replace(/\s/g, '')}`;
      }).join(',')
      : '';
    return [name, `${parameterTypes}=>${result.replace(/\s/g, '')}`];
  }));
const frontendSignatures = signatures(interfaceBlock);
const workerCalls = [...workerSource.matchAll(/requireSession\(\)\.([a-zA-Z_$][\w$]*)/g)].map((match) => match[1]);
for (const method of new Set(workerCalls)) {
  if (!frontendMethods.includes(method)) throw new Error(`Worker calls ${method}(), but RendererSession does not declare it.`);
}

const gluePath = path.join(artifactDir, 'sono_renderer_renderer.js');
const wasmPath = path.join(artifactDir, 'sono_renderer_renderer_bg.wasm');
const declarationPath = path.join(artifactDir, 'sono_renderer_renderer.d.ts');
const declarations = readFileSync(declarationPath, 'utf8');
const declaredClass = declarations.match(/export class RendererSession\s*\{([\s\S]*?)\n\}/)?.[1];
if (!declaredClass) throw new Error(`Generated TypeScript declarations do not export RendererSession: ${declarationPath}`);
const generatedMethods = new Set([...declaredClass.matchAll(/^\s*([a-zA-Z_$][\w$]*)\s*\([^\n]*\):/gm)].map((match) => match[1]));
const generatedSignatures = signatures(declaredClass);
const wasmBytes = readFileSync(wasmPath);
const wasmExports = new Set(WebAssembly.Module.exports(new WebAssembly.Module(wasmBytes)).map(({ name }) => name));

const missingDeclarations = frontendMethods.filter((method) => !generatedMethods.has(method));
const mismatchedDeclarations = frontendMethods.filter((method) => (
  frontendSignatures.has(method) && generatedSignatures.has(method) &&
  frontendSignatures.get(method) !== generatedSignatures.get(method)
));
const missingWasmExports = frontendMethods.filter((method) => !wasmExports.has(`renderersession_${method}`));
if (missingDeclarations.length || mismatchedDeclarations.length || missingWasmExports.length) {
  throw new Error([
    'Frontend/WASM interface mismatch.',
    missingDeclarations.length ? `Missing generated JS declarations: ${missingDeclarations.join(', ')}` : '',
    mismatchedDeclarations.length ? `Generated JS signatures differ: ${mismatchedDeclarations.map((method) => `${method} expects ${frontendSignatures.get(method)} but bindings declare ${generatedSignatures.get(method)}`).join('; ')}` : '',
    missingWasmExports.length ? `Missing WebAssembly exports: ${missingWasmExports.map((method) => `renderersession_${method}`).join(', ')}` : ''
  ].filter(Boolean).join('\n'));
}

const bindings = await import(`${pathToFileURL(gluePath).href}?compatibility-check=${Date.now()}`);
await bindings.default({ module_or_path: new Uint8Array(wasmBytes) });
const session = new bindings.RendererSession();
try {
  const missingRuntimeMethods = frontendMethods.filter((method) => typeof session[method] !== 'function');
  if (missingRuntimeMethods.length) {
    throw new Error(`Generated JavaScript does not expose callable RendererSession methods: ${missingRuntimeMethods.join(', ')}`);
  }
} finally {
  session.free();
}

console.log(`Renderer interface compatible: ${frontendMethods.length} frontend methods match ${path.relative(webRoot, artifactDir)} JS and WASM artifacts.`);
