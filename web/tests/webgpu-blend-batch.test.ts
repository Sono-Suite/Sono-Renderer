import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

type GpuBatchTuple = [number, number, number] | [number, number, number, number];
type NormalizedBatch = { texture: number; first: number; count: number; blendMode: number };

function buildBatchesFromDraws(draws: Array<{ texture: number; blend_mode?: number }>): NormalizedBatch[] {
  const batches: NormalizedBatch[] = [];
  for (let index = 0; index < draws.length; index++) {
    const draw = draws[index];
    const blendMode = draw.blend_mode ?? 0;
    const last = batches[batches.length - 1];
    if (last && last.texture === draw.texture && last.blendMode === blendMode) last.count++;
    else batches.push({ texture: draw.texture, first: index, count: 1, blendMode });
  }
  return batches;
}

function normalizeBatchTable(raw: GpuBatchTuple[]): NormalizedBatch[] {
  return raw.map(([texture, first, count, blendMode = 0]) => ({ texture, first, count, blendMode }));
}

test('contiguous (texture, blendMode) batching breaks Normal -> Additive -> Normal without reordering', () => {
  const draws = [
    { texture: 2, blend_mode: 0 },
    { texture: 2, blend_mode: 0 },
    { texture: 2, blend_mode: 1 },
    { texture: 2, blend_mode: 1 },
    { texture: 2, blend_mode: 0 }
  ];
  const batches = buildBatchesFromDraws(draws);
  assert.deepEqual(batches, [
    { texture: 2, first: 0, count: 2, blendMode: 0 },
    { texture: 2, first: 2, count: 2, blendMode: 1 },
    { texture: 2, first: 4, count: 1, blendMode: 0 }
  ]);
});

test('batch table accepts both legacy 3-tuples (default normal) and 4-tuples with blend_mode', () => {
  const legacy: GpuBatchTuple[] = [
    [0, 0, 10],
    [2, 10, 4]
  ];
  assert.deepEqual(normalizeBatchTable(legacy), [
    { texture: 0, first: 0, count: 10, blendMode: 0 },
    { texture: 2, first: 10, count: 4, blendMode: 0 }
  ]);

  const modern: GpuBatchTuple[] = [
    [0, 0, 10, 0],
    [2, 10, 2, 0],
    [2, 12, 3, 1],
    [2, 15, 1, 0]
  ];
  assert.deepEqual(normalizeBatchTable(modern), [
    { texture: 0, first: 0, count: 10, blendMode: 0 },
    { texture: 2, first: 10, count: 2, blendMode: 0 },
    { texture: 2, first: 12, count: 3, blendMode: 1 },
    { texture: 2, first: 15, count: 1, blendMode: 0 }
  ]);
});

test('omitted blend_mode defaults to normal (0) and merges with explicit normal draws', () => {
  const batches = buildBatchesFromDraws([
    { texture: 0 },
    { texture: 0, blend_mode: 0 },
    { texture: 0, blend_mode: 1 }
  ]);
  assert.deepEqual(batches, [
    { texture: 0, first: 0, count: 2, blendMode: 0 },
    { texture: 0, first: 2, count: 1, blendMode: 1 }
  ]);
});

test('webgpu.ts and renderer.worker.ts preserve 3/4-tuple compatibility and pipelineAdditive binding', () => {
  const webgpuSrc = readFileSync(resolve(import.meta.dirname, '../src/lib/renderer/webgpu.ts'), 'utf8');
  assert.match(webgpuSrc, /GpuFrameBatch\s*=\s*\[number,\s*number,\s*number\]\s*\|\s*\[number,\s*number,\s*number,\s*number\]/);
  assert.match(webgpuSrc, /batch\.blendMode === 1 \? this\.pipelineAdditive : this\.pipeline/);
  const pipelineSwitches = webgpuSrc.match(/batch\.blendMode === 1 \? this\.pipelineAdditive : this\.pipeline/g) ?? [];
  assert.equal(pipelineSwitches.length, 3, 'all 3 draw loops must bind pipelineAdditive for blendMode === 1');

  const workerSrc = readFileSync(resolve(import.meta.dirname, '../src/lib/renderer/renderer.worker.ts'), 'utf8');
  assert.match(workerSrc, /hasBlendColumn/);
  assert.match(workerSrc, /draw\.blend_mode \?\? 0/);
});
