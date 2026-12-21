import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const repo = path.resolve(process.argv[2] ?? '..');
const nativePath = path.resolve(process.argv[3] ?? path.join(repo, 'target/real-chart-qualification/artifact.json'));
const bindings = path.resolve(process.env.RENDERER_WASM_BINDINGS_DIR ?? process.argv[4] ?? 'static/renderer-wasm');
const output = path.resolve(process.argv[5] ?? path.join(repo, 'target/native-wasm-differential.json'));
const native = JSON.parse(readFileSync(nativePath, 'utf8'));
const expectedChartNames = ['baumkuchen', 'displayholic', 'horizon_dreamer', 'armageddon', 'larp_64x', 'exorcist', 'bike'];
if (native.schema !== 1 || !Array.isArray(native.charts) || native.charts.length !== expectedChartNames.length ||
    new Set(native.charts.map((chart) => chart?.name)).size !== expectedChartNames.length ||
    expectedChartNames.some((name) => !native.charts.some((chart) => chart?.name === name))) {
  throw new Error(`Native evidence must be schema 1 with all seven chart cases: ${nativePath}`);
}

const mapping = {
  baumkuchen: ['TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz', 'TestingSuite/Next Sekai Engine/levels/larp 64x/ProSeka Faithful 0.8.4.scp'],
  displayholic: ['TestingSuite/Next Sekai Engine/levels/ABM - DISPLAYHOLIC/displayholic full.json.gz', 'TestingSuite/Next Sekai Engine/levels/larp 64x/ProSeka Faithful 0.8.4.scp'],
  horizon_dreamer: ['TestingSuite/Horizon/dreamer.json.gz', 'TestingSuite/Horizon/project(1).scp'],
  armageddon: ['TestingSuite/Next Sekai Engine/levels/Touhou - ARMAGEDDON/Armageddon.json.gz', 'TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp'],
  larp_64x: ['TestingSuite/Next Sekai Engine/levels/larp 64x/larp 64x.json.gz', 'TestingSuite/Next Sekai Engine/levels/larp 64x/ProSeka Faithful 0.8.4.scp'],
  exorcist: ['TestingSuite/Next Sekai Engine/levels/exorcist/exorcist.json.gz', 'TestingSuite/Next Sekai Engine/levels/larp 64x/ProSeka Faithful 0.8.4.scp'],
  bike: ['TestingSuite/Next Sekai Engine/levels/bike/bike.json.gz', 'TestingSuite/Next Sekai Engine/levels/larp 64x/ProSeka Faithful 0.8.4.scp']
};
const modulePath = path.join(bindings, 'sono_renderer_renderer.js');
const wasmPath = path.join(bindings, 'sono_renderer_renderer_bg.wasm');
const wasm = await import(pathToFileURL(modulePath));
await wasm.default({ module_or_path: readFileSync(wasmPath) });
const sha1 = (bytes) => createHash('sha1').update(bytes).digest('hex');
const results = [];
const errors = [];

for (const chart of native.charts) {
  const mapped = mapping[chart.name];
  if (!mapped || chart.frames?.length !== 2) throw new Error(`Missing expected native/chart mapping: ${chart.name}`);
  const [level, resources] = mapped;
  const session = new wasm.RendererSession();
  try {
    for (const [method, file] of [['load_engine', chart.engine], ['load_level', level], ['load_resources', resources]]) {
      const fixture = path.resolve(repo, file);
      let bytes;
      try { bytes = new Uint8Array(readFileSync(fixture)); }
      catch (cause) { throw new Error(`${chart.name}: required fixture missing: ${fixture}`, { cause }); }
      session[method](bytes);
    }
    const wasmFrames = [];
    for (const frameIndex of [0, 60, 60, 0]) {
      const rgb = session.render_frame(frameIndex, 60, 128, 72);
      const summary = JSON.parse(session.frame_summary_json());
      const audio = JSON.parse(session.frame_audio_events_json());
      wasmFrames.push({ frame_index: frameIndex, draw_count: summary.skin_draws, vm_evaluations: summary.vm_evaluations, audio_effect_events: summary.audio_effect_events, host_audio_event_count: Array.isArray(audio) ? audio.length : null, unsupported: summary.unsupported, rgb_sha1: sha1(rgb) });
    }
    const counterComparisons = [];
    for (let i = 0; i < 2; i++) {
      const nativeFrame = chart.frames[i];
      const actual = wasmFrames[i];
      const counters = { time: nativeFrame.time, native_draw_count: nativeFrame.draws, wasm_draw_count: actual.draw_count, native_vm_evaluations: nativeFrame.evaluations, wasm_vm_evaluations: actual.vm_evaluations };
      counters.draw_count_delta = actual.draw_count - nativeFrame.draws;
      counters.vm_evaluations_delta = actual.vm_evaluations - nativeFrame.evaluations;
      counterComparisons.push(counters);
      for (const key of ['draws', 'evaluations']) {
        const wasmKey = key === 'draws' ? 'draw_count' : 'vm_evaluations';
        if (actual[wasmKey] !== nativeFrame[key]) errors.push(`${chart.name} t=${nativeFrame.time}: ${wasmKey} ${actual[wasmKey]} != native ${nativeFrame[key]}`);
      }
      if (actual.frame_index / 60 !== nativeFrame.time) errors.push(`${chart.name}: frame time mismatch at index ${i}`);
    }
    if (wasmFrames[1].rgb_sha1 !== wasmFrames[2].rgb_sha1 || wasmFrames[0].rgb_sha1 !== wasmFrames[3].rgb_sha1) {
      errors.push(`${chart.name}: repeated/backward seek RGB output is nondeterministic`);
    }
    results.push({ name: chart.name, status: counterComparisons.every((item) => item.draw_count_delta === 0 && item.vm_evaluations_delta === 0) ? 'passed' : 'failed', native_wasm_counters: counterComparisons, wasm_seek_replay: { forward_repeat_rgb_equal: wasmFrames[1].rgb_sha1 === wasmFrames[2].rgb_sha1, backward_seek_rgb_equal: wasmFrames[0].rgb_sha1 === wasmFrames[3].rgb_sha1, rgb_sha1: wasmFrames.map((frame) => frame.rgb_sha1) }, native_audio_event_counts: chart.frames.map((frame) => frame.audio_events), wasm_audio_effect_event_counts: wasmFrames.slice(0, 2).map((frame) => frame.audio_effect_events), wasm_host_audio_event_counts: wasmFrames.slice(0, 2).map((frame) => frame.host_audio_event_count), wasm_unsupported: wasmFrames[0].unsupported });
  } finally { session.free(); }
}

const artifact = {
  schema: 1,
  provenance: { native_artifact: path.relative(repo, nativePath).replaceAll('\\', '/'), wasm_bindings: bindings, test: 'native-wasm-differential.mjs', source: 'same real chart, engine, and resource fixture files loaded through native qualification and generated wasm-bindgen RendererSession' },
  result: errors.length ? 'failed' : 'passed',
  comparison: 'Exact draw counts and VM evaluation counts at t=0 and t=1 are required; repeated frame and backward seek RGB hashes must match within WASM.',
  limitations: ['Native Watch report audio_events and WASM audio_effect_events/frame_audio_events_json are different interfaces and are recorded without claiming parity.', 'WASM frame_summary_json marks runtime_ui_composition and web_gpu unsupported; scoring state is not exposed by this RendererSession API.', 'Native FrameSession RGB hash is not compared with WASM raster RGB because the native qualification configures additional engine/UI/render resources and does not expose an equivalent frame path.'],
  charts: results,
  errors
};
mkdirSync(path.dirname(output), { recursive: true });
writeFileSync(output, `${JSON.stringify(artifact, null, 2)}\n`);
console.log(JSON.stringify({ output, result: artifact.result, charts: results.length, errors }, null, 2));
if (errors.length) process.exitCode = 1;
