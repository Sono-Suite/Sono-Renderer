import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { test } from 'node:test';
import {
  describeCleanupWarning,
  removeTemporaryDirectory,
  stopBrowserProcess,
  waitForChildExit
} from '../scripts/browser-session-cleanup.mjs';

function fakeError(code: string) {
  return Object.assign(new Error(`${code}: operation not permitted`), { code });
}

function fakeChild({ exitOnKill = true } = {}) {
  const emitter = new EventEmitter();
  const child = Object.assign(emitter, {
    pid: 4242,
    exitCode: null as number | null,
    signalCode: null as string | null,
    killCalls: 0,
    kill() {
      this.killCalls += 1;
      if (exitOnKill) queueMicrotask(() => { this.exitCode = null; this.signalCode = 'SIGTERM'; emitter.emit('exit', null, 'SIGTERM'); });
      return true;
    }
  });
  return child;
}

const noSleep = async () => {};

test('removal retries injected EPERM failures and reports success once the directory is gone', async () => {
  const attempts: string[] = [];
  const sleeps: number[] = [];
  const result = await removeTemporaryDirectory('profile', {
    remove: async (target) => {
      attempts.push(target);
      if (attempts.length < 3) throw fakeError('EPERM');
    },
    attempts: 20,
    retryDelayMs: 7,
    sleep: async (ms: number) => { sleeps.push(ms); }
  });
  assert.deepEqual(result, { removed: true, attempts: 3 });
  assert.equal(attempts.length, 3);
  assert.deepEqual(sleeps, [7, 7]);
});

test('persistent EPERM is bounded and returned as a result instead of throwing', async () => {
  let calls = 0;
  const sleeps: number[] = [];
  const result = await removeTemporaryDirectory('profile', {
    remove: async () => { calls += 1; throw fakeError('EPERM'); },
    attempts: 5,
    retryDelayMs: 1,
    sleep: async (ms: number) => { sleeps.push(ms); }
  });
  assert.equal(result.removed, false);
  assert.equal(result.attempts, 5);
  assert.equal(calls, 5);
  assert.equal(sleeps.length, 4, 'no sleep after the final attempt');
  assert.equal((result.error as NodeJS.ErrnoException).code, 'EPERM');
});

test('a successful first removal does not sleep', async () => {
  let sleeps = 0;
  const result = await removeTemporaryDirectory('profile', {
    remove: async () => {},
    sleep: async () => { sleeps += 1; }
  });
  assert.deepEqual(result, { removed: true, attempts: 1 });
  assert.equal(sleeps, 0);
});

test('waitForChildExit resolves true on exit and false on timeout', async () => {
  const exiting = fakeChild();
  setTimeout(() => { exiting.exitCode = 0; exiting.emit('exit', 0, null); }, 5);
  assert.equal(await waitForChildExit(exiting, 1000), true);

  const hanging = fakeChild();
  assert.equal(await waitForChildExit(hanging, 10), false);

  const alreadyDone = fakeChild();
  alreadyDone.exitCode = 0;
  assert.equal(await waitForChildExit(alreadyDone, 10), true);
});

test('stopBrowserProcess waits for exit and terminates the process tree on Windows only', async () => {
  const killedTrees: number[] = [];
  const windows = fakeChild();
  assert.equal(await stopBrowserProcess(windows, {
    platform: 'win32',
    killTree: async (pid: number) => { killedTrees.push(pid); return true; },
    timeoutMs: 1000
  }), true);
  assert.equal(windows.killCalls, 1);
  assert.deepEqual(killedTrees, [4242]);

  const linux = fakeChild();
  assert.equal(await stopBrowserProcess(linux, {
    platform: 'linux',
    killTree: async () => { throw new Error('must not be called off Windows'); },
    timeoutMs: 1000
  }), true);
  assert.equal(linux.killCalls, 1);
});

test('stopBrowserProcess reports a browser that never exits so the caller can warn', async () => {
  const stuck = fakeChild({ exitOnKill: false });
  assert.equal(await stopBrowserProcess(stuck, { platform: 'linux', timeoutMs: 10 }), false);
});

test('stopBrowserProcess does not signal a child that has already exited', async () => {
  const done = fakeChild();
  done.exitCode = 0;
  assert.equal(await stopBrowserProcess(done, { platform: 'linux', timeoutMs: 10 }), true);
  assert.equal(done.killCalls, 0);
});

test('cleanup-only warning states it does not change a passing verification', () => {
  const message = describeCleanupWarning({
    directory: '/repo/web/target/edge-verify-x',
    cleanup: { removed: false, attempts: 20, error: fakeError('EPERM') },
    verificationPassed: true
  });
  assert.match(message, /^WARNING: /);
  assert.match(message, /cleanup-only warning and does not change the test result/);
  assert.match(message, /EPERM: operation not permitted/);
  assert.doesNotMatch(message, /::warning/);
});

test('cleanup warning on a failed verification says it is not the cause of the failure', () => {
  const message = describeCleanupWarning({
    directory: 'p',
    cleanup: { removed: false, attempts: 3, error: fakeError('EBUSY') },
    verificationPassed: false,
    githubActions: true
  });
  assert.match(message, /^::warning title=Browser temporary-directory cleanup::/);
  assert.match(message, /is not the cause of that failure/);
});
