// Read-only execution of the existing desktop binary. All writable locations
// and reference outputs are isolated beneath this browser project's directory.
import { spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const root = fileURLToPath(new URL('../', import.meta.url));
const repository = path.resolve(root, '..');
const artifacts = path.join(root, 'artifacts');
const localState = path.join(root, 'target', 'desktop-state');
mkdirSync(artifacts, { recursive: true });
mkdirSync(localState, { recursive: true });
const fixture = path.join(repository, 'TestingSuite', 'Horizon');
const binary = process.env.SONO_DESKTOP_BINARY ?? path.join(repository, 'target', 'release', 'renderer.exe');
const hud = process.env.SONO_REFERENCE_HUD === '1';
const tail = process.env.SONO_REFERENCE_END === '1';
if (hud && tail) throw new Error('Select HUD or tail reference mode, not both.');
const config = path.join(artifacts, tail ? 'horizon-end-config.json' : hud ? 'horizon-hud-config.json' : 'horizon-parity-config.json');
const ui = hud ? { ...JSON.parse(readFileSync(path.join(repository, 'ui-profiles/default.json'), 'utf8')), asset_pack: path.join(repository, 'assets/presentation-pack.json'), asset_root: path.join(repository, 'assets'), animate_score_count: true } : { enabled: false, mode: 'off' };
if (hud) {
  // The installed desktop binary's regression input hasher treats pack:// as
  // filesystem paths. Resolve them explicitly for this genuine native capture.
  // The browser still resolves the original pack:// profile from its local ZIP.
  const pack = JSON.parse(readFileSync(path.join(repository, 'assets/presentation-pack.json'), 'utf8'));
  ui.assets = Object.fromEntries(Object.entries(ui.assets).map(([alias, reference]) => {
    const [id, aspect] = reference.slice('pack://'.length).split('@');
    const entry = pack.assets.find((asset) => asset.id === id);
    const source = entry.variants?.find((variant) => aspect && variant.selector?.aspect_ratio === aspect)?.source ?? entry.source;
    return [alias, path.join(repository, 'assets', source)];
  }));
  ui.asset_pack = null;
  ui.asset_root = null;
}
writeFileSync(config, JSON.stringify({
  engine: path.join(fixture, 'Horizon.zip'), resources: path.join(fixture, 'project(1).scp'), level: path.join(fixture, 'dreamer.json.gz'),
  fps: 60, start_time: 0, duration: tail ? 128 : hud ? 12 : 3, width: 320, height: 180,
  backend: 'cpu', execution_mode: 'interpreter', parallel_watch_updates: false,
  ui, watermark: { enabled: false },
  layers: { particles: true, bgm: false, sfx: false }, frame_pipeline: false
}, null, 2));
const args = ['regression', 'update', config, '--reference', path.join(artifacts, tail ? 'desktop-horizon-end' : hud ? 'desktop-horizon-hud' : 'desktop-horizon'), '--fixture', tail ? 'browser-horizon-end' : hud ? 'browser-horizon-hud' : 'browser-horizon-cpu', '--timing-samples', '1', '--resolution', '320x180'];
// Horizon's only BPM is 150 and its last authored #BEAT is 310 (124 s).
for (const time of tail ? [123, 124, 126] : hud ? [0, 0.5, 2, 10] : [0, 1 / 60, 0.5, 1, 2]) args.push('--checkpoint', String(time));
const result = spawnSync(binary, args, { cwd: root, encoding: 'utf8', env: { ...process.env, LOCALAPPDATA: localState, TEMP: localState, TMP: localState, CARGO_TARGET_DIR: path.join(root, 'target') } });
writeFileSync(path.join(artifacts, tail ? 'desktop-end-execution.json' : hud ? 'desktop-hud-execution.json' : 'desktop-reference-execution.json'), JSON.stringify({ binary, sha256: createHash('sha256').update(readFileSync(binary)).digest('hex'), args, exitCode: result.status, stdout: result.stdout, stderr: result.stderr, error: result.error?.message }, null, 2));
process.stdout.write(result.stdout ?? '');
process.stderr.write(result.stderr ?? '');
if (result.error) throw result.error;
process.exitCode = result.status ?? 1;
