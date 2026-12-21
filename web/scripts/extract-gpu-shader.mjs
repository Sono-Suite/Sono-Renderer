// Maintenance only; normal builds use the independently vendored WGSL file.
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
const root = fileURLToPath(new URL('../', import.meta.url));
const source = path.join(process.argv[2] ?? path.resolve(root, '..'), 'src/gpu_render.rs');
const output = path.join(root, 'src/lib/renderer/sprites.wgsl');
if (existsSync(output)) throw new Error('Refusing to overwrite the browser shader; review upstream changes manually.');
const shader = readFileSync(source, 'utf8').match(/const SHADER: &str = r#"([\s\S]*?)"#;/)?.[1];
if (!shader) throw new Error('Upstream WGSL shader was not found.');
writeFileSync(output, '// Copied from Sono-Renderer src/gpu_render.rs (AGPL-3.0-or-later; see LICENSE and LICENSE-EXCEPTIONS.md). See crates/renderer-core/UPSTREAM.md.\n' + shader);
