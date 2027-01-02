import assert from 'node:assert/strict';
import { test } from 'node:test';
import { isCompiledLogicFault } from '../src/lib/renderer/compiled-logic.ts';

test('only a trap while compiled callbacks run replaces the renderer', () => {
  const trap = new WebAssembly.RuntimeError('unreachable');
  assert.equal(isCompiledLogicFault(trap, 39), true);
  assert.equal(isCompiledLogicFault(trap, 0), false);
  assert.equal(isCompiledLogicFault(new Error('unsupported level'), 39), false);
});
