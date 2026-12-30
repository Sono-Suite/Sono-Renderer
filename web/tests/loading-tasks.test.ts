import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createLoadingTasks, type LoadingMap } from '../src/lib/components/loading-tasks.ts';

function snapshot(tasks: ReturnType<typeof createLoadingTasks>): () => LoadingMap {
  let current: LoadingMap = {};
  // Keep the subscription open for the whole test, so the getter always sees the latest map.
  tasks.subscribe((value) => (current = value));
  return () => current;
}

test('run shows the message while the task is pending and clears it on success', async () => {
  const tasks = createLoadingTasks(async () => {});
  const now = snapshot(tasks);
  let seen: string | undefined;
  const result = await tasks.run('level', 'Loading level…', () => {
    seen = now().level?.message;
    return 42;
  });
  assert.equal(result, 42);
  assert.equal(seen, 'Loading level…');
  assert.equal(now().level, undefined);
});

test('a rejected task clears its entry and rethrows the reason', async () => {
  const tasks = createLoadingTasks(async () => {});
  const now = snapshot(tasks);
  await assert.rejects(tasks.run('level', 'Loading level…', () => Promise.reject(new Error('bad level'))), /bad level/);
  assert.equal(now().level, undefined);
});

test('blocking tasks wait for a paint before the task starts', async () => {
  const order: string[] = [];
  const tasks = createLoadingTasks(async () => {
    order.push('paint');
  });
  const now = snapshot(tasks);
  await tasks.run('image', 'Saving image…', () => {
    order.push('task');
    assert.equal(now().image?.blocking, true);
  }, { blocking: true });
  assert.deepEqual(order, ['paint', 'task']);
});

test('non-blocking tasks do not wait for a paint', async () => {
  const order: string[] = [];
  const tasks = createLoadingTasks(async () => {
    order.push('paint');
  });
  await tasks.run('level', 'Loading level…', () => order.push('task'));
  assert.deepEqual(order, ['task']);
});

test('nested tasks under one key keep the entry until the last one ends', () => {
  const tasks = createLoadingTasks(async () => {});
  const now = snapshot(tasks);
  const endOuter = tasks.begin('resources', 'Reading resource archive…');
  const endInner = tasks.begin('resources', 'Loading resources…');
  assert.equal(now().resources?.message, 'Loading resources…');
  endInner();
  assert.equal(now().resources?.message, 'Loading resources…');
  endInner();
  endOuter();
  assert.equal(now().resources, undefined);
});

test('update renames a running task without changing its count', () => {
  const tasks = createLoadingTasks(async () => {});
  const now = snapshot(tasks);
  const end = tasks.begin('preview', 'Preparing preview…');
  tasks.update('preview', 'Loading resources…');
  assert.equal(now().preview?.message, 'Loading resources…');
  end();
  assert.equal(now().preview, undefined);
  tasks.update('preview', 'ignored while idle');
  assert.equal(now().preview, undefined);
});

test('begin returns an end function that clears the entry', () => {
  const tasks = createLoadingTasks(async () => {});
  const now = snapshot(tasks);
  const end = tasks.begin('export', 'Starting export…');
  assert.equal(now().export?.message, 'Starting export…');
  end();
  assert.equal(now().export, undefined);
});
