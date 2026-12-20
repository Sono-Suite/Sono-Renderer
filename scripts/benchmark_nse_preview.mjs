#!/usr/bin/env node
import { createHash } from 'node:crypto';
import { spawn } from 'node:child_process';
import { cpus, availableParallelism, totalmem } from 'node:os';
import { mkdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import { basename, resolve } from 'node:path';
import { performance } from 'node:perf_hooks';

function argumentsMap(values) {
  const result = new Map();
  for (let index = 0; index < values.length; index += 2) {
    const key = values[index];
    if (!key?.startsWith('--') || values[index + 1] === undefined) {
      throw new Error(`Expected --name value arguments; found ${key ?? '<end>'}`);
    }
    result.set(key.slice(2), values[index + 1]);
  }
  return result;
}

const args = argumentsMap(process.argv.slice(2));
const required = ['renderer', 'engine', 'level', 'resources', 'output'];
for (const name of required) if (!args.has(name)) throw new Error(`Missing --${name}`);
const renderer = resolve(args.get('renderer'));
const engine = resolve(args.get('engine'));
const level = resolve(args.get('level'));
const resources = resolve(args.get('resources'));
const music = args.has('music') ? resolve(args.get('music')) : undefined;
const mv = args.has('mv') ? resolve(args.get('mv')) : undefined;
const outputPath = resolve(args.get('output'));
const label = args.get('label') ?? basename(renderer);
const runs = Number(args.get('runs') ?? 3);
const targetSeconds = Number(args.get('time') ?? 10);
const firstFrameTime = Number(args.get('first-frame-time') ?? targetSeconds);
const fps = Number(args.get('fps') ?? 60);
const exportFps = Number(args.get('export-fps') ?? 30);
const width = Number(args.get('width') ?? 1280);
const height = Number(args.get('height') ?? 720);
const exportOnly = args.get('export-only') === 'true';
if (!Number.isInteger(runs) || runs < 1 || runs > 100) throw new Error('--runs must be an integer in 1..=100');
if (!Number.isFinite(targetSeconds) || targetSeconds <= 0) throw new Error('--time must be positive');
if (!Number.isFinite(firstFrameTime) || firstFrameTime < 0) throw new Error('--first-frame-time must be zero or positive');
if (!Number.isInteger(fps) || fps < 1 || fps > 240) throw new Error('--fps must be in 1..=240');
if (!Number.isInteger(exportFps) || exportFps < 1 || exportFps > 240) throw new Error('--export-fps must be in 1..=240');
if (!Number.isInteger(width) || width < 2 || !Number.isInteger(height) || height < 2) throw new Error('Resolution must use positive integer dimensions.');
if (exportOnly && !music) throw new Error('--export-only true requires --music so render-video receives its required input.');
await mkdir(outputPath, { recursive: true });

async function sha256(path) {
  return createHash('sha256').update(await readFile(path)).digest('hex');
}

async function execute(command, commandArgs) {
  const started = performance.now();
  const child = spawn(command, commandArgs, { windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
  let stdout = '';
  let stderr = '';
  child.stdout.setEncoding('utf8').on('data', chunk => stdout += chunk);
  child.stderr.setEncoding('utf8').on('data', chunk => stderr += chunk);
  const exitCode = await new Promise((resolveExit, reject) => {
    child.once('error', reject);
    child.once('close', resolveExit);
  });
  const processWallMs = performance.now() - started;
  if (exitCode !== 0) throw new Error(`${basename(command)} exited ${exitCode}\n${stderr}\n${stdout}`);
  return { stdout, stderr, processWallMs };
}

async function measurePreview(mode, iteration) {
  const renderTime = mode === 'first-frame-cpu' ? firstFrameTime : targetSeconds;
  const framePath = resolve(outputPath, `${label}-${mode}-${iteration}.ppm`);
  const commandArgs = [
    'run-watch', engine, level, '--resources', resources,
    '--time', String(renderTime), '--width', String(width), '--height', String(height),
    '--profile', '--no-vm-accounting', '--output', framePath,
  ];
  if (mode === 'sequential-preview') commandArgs.push('--advance-from-zero-fps', String(fps));
  const { stdout, stderr, processWallMs } = await execute(renderer, commandArgs);
  const frame = stdout.match(/Watch CPU profile: frame=([0-9.]+)ms .*?scheduling=([0-9.]+)ms activation=([0-9.]+)ms updateSequential=([0-9.]+)ms updateParallel=([0-9.]+)ms/);
  const entities = stdout.match(/runtime entities: (\d+), active entities: (\d+), callbacks: (\d+), Draw commands: (\d+)/);
  const sweep = stdout.match(/Watch frame execution elapsed: ([0-9.]+)s/);
  if (!frame || !entities || !sweep) throw new Error('run-watch output did not include all benchmark profile fields.');
  const result = {
    workload: mode,
    iteration,
    process_wall_ms: +processWallMs.toFixed(3),
    watch_sweep_seconds: Number(sweep[1]),
    final_frame_ms: Number(frame[1]),
    scheduling_ms: Number(frame[2]),
    activation_ms: Number(frame[3]),
    update_sequential_ms: Number(frame[4]),
    update_parallel_ms: Number(frame[5]),
    runtime_entities: Number(entities[1]),
    active_entities: Number(entities[2]),
    callbacks: Number(entities[3]),
    draw_commands: Number(entities[4]),
    cpu_frame_sha256: await sha256(framePath),
  };
  await rm(framePath, { force: true });
  return result;
}

async function measureExport(iteration) {
  const videoPath = resolve(outputPath, `${label}-offline-export-${iteration}.mp4`);
  const exportArgs = [
    'render-video', engine, resources, level, music, videoPath,
    '--start-time', '0', '--duration', String(targetSeconds),
    '--fps', String(exportFps), '--width', String(width), '--height', String(height),
    '--backend', 'cpu', '--no-bgm', '--no-ui', '--profile',
  ];
  if (mv) exportArgs.push('--mv', mv);
  const { stdout, stderr, processWallMs } = await execute(renderer, exportArgs);
  const total = stderr.match(/Total export:\s*([0-9.]+)s/);
  const throughput = stderr.match(/Effective throughput \(including first frame\):\s*([0-9.]+) fps/);
  const frames = stdout.match(/submitted deterministic frames:\s*(\d+)/);
  if (!total || !throughput || !frames) {
    await writeFile(resolve(outputPath, `${label}-offline-export-${iteration}.log`), `${stderr}\n${stdout}`);
    throw new Error(`render-video output did not include all offline-export benchmark fields; see ${label}-offline-export-${iteration}.log.`);
  }
  const result = {
    workload: 'offline-export',
    iteration,
    process_wall_ms: +processWallMs.toFixed(3),
    export_seconds: Number(total[1]),
    effective_fps: Number(throughput[1]),
    submitted_frames: Number(frames[1]),
    output_bytes: (await stat(videoPath)).size,
  };
  await rm(videoPath, { force: true });
  return result;
}

const results = [];
for (let iteration = 1; iteration <= runs; iteration++) {
  if (!exportOnly) {
    results.push(await measurePreview('first-frame-cpu', iteration));
    results.push(await measurePreview('sequential-preview', iteration));
  }
  if (music) results.push(await measureExport(iteration));
}

function median(values) {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
}

const provenance = {};
for (const [name, path] of Object.entries({ renderer, engine, level, resources, ...(music ? { music } : {}), ...(mv ? { mv } : {}) })) {
  provenance[name] = { path, bytes: (await stat(path)).size, sha256: await sha256(path) };
}
const processorModels = [...new Set(cpus().map(cpu => cpu.model))];
const report = {
  schema_version: 1,
  label,
  captured_at: new Date().toISOString(),
  environment: { platform: process.platform, architecture: process.arch, processor_models: processorModels, logical_cpu_count: availableParallelism(), total_memory_bytes: totalmem() },
  inputs: provenance,
  settings: { target_seconds: targetSeconds, first_frame_time_seconds: firstFrameTime, preview_fps: fps, export_fps: music ? exportFps : null, resolution: `${width}x${height}`, preview_backend: 'native CPU PPM render', export_backend: music ? `native CPU MP4; UI and BGM disabled; MV ${mv ? 'enabled' : 'disabled'}` : null, repetitions: runs },
  results,
  medians: Object.fromEntries([...new Set(results.map(result => result.workload))].map(workload => {
    const rows = results.filter(result => result.workload === workload);
    const primary = workload === 'offline-export' ? 'effective_fps' : 'process_wall_ms';
    return [workload, { primary_metric: primary, median: median(rows.map(row => row[primary])), frame_hashes: workload === 'offline-export' ? undefined : [...new Set(rows.map(row => row.cpu_frame_sha256))] }];
  })),
};
await writeFile(resolve(outputPath, `${label}.json`), `${JSON.stringify(report, null, 2)}\n`);
for (const [workload, result] of Object.entries(report.medians)) {
  console.log(`${workload}: median ${result.primary_metric}=${result.median}${result.frame_hashes ? `; CPU frame SHA-256 ${result.frame_hashes.join(', ')}` : ''}`);
}
console.log(`Wrote ${resolve(outputPath, `${label}.json`)}`);
