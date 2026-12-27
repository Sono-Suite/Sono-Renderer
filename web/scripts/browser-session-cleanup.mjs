import { execFile } from 'node:child_process';
import { rm as fsRm } from 'node:fs/promises';
import { setTimeout as delay } from 'node:timers/promises';

// Best-effort browser lifecycle helpers for browser-check.mjs. Nothing here
// decides test pass/fail: callers keep assertion failures blocking and only
// use these results to decide whether a cleanup warning is printed.

export const DEFAULT_CLEANUP_ATTEMPTS = 20;
export const DEFAULT_CLEANUP_RETRY_DELAY_MS = 250;

function hasExited(child) {
  return child.exitCode !== null || child.signalCode !== null;
}

// Resolves true when the child has exited, false if it is still running after timeoutMs.
export async function waitForChildExit(child, timeoutMs = 10000) {
  if (hasExited(child)) return true;
  let timer;
  const exited = new Promise((resolve) => child.once('exit', () => resolve(true)));
  const timedOut = new Promise((resolve) => { timer = setTimeout(() => resolve(false), timeoutMs); });
  try {
    return await Promise.race([exited, timedOut]);
  } finally {
    clearTimeout(timer);
  }
}

// Windows browsers spawn child processes that keep profile files locked after the
// launcher exits, so the whole tree is terminated there. Resolves false (never throws)
// when taskkill reports failure, because cleanup must not turn into a test failure.
export function killProcessTreeWindows(pid) {
  return new Promise((resolve) => {
    execFile('taskkill', ['/pid', String(pid), '/T', '/F'], { windowsHide: true }, (error) => resolve(!error));
  });
}

// Stops the browser and waits until the launcher process has exited, so that the
// profile directory is not removed while the browser still holds it open.
export async function stopBrowserProcess(child, {
  platform = process.platform,
  killTree = killProcessTreeWindows,
  timeoutMs = 10000
} = {}) {
  if (!hasExited(child)) child.kill();
  if (platform === 'win32' && child.pid) await killTree(child.pid);
  return waitForChildExit(child, timeoutMs);
}

// Removes a directory with bounded retries. Returns a result instead of throwing so the
// caller can classify the failure as cleanup-only.
export async function removeTemporaryDirectory(directory, {
  remove = (target) => fsRm(target, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }),
  attempts = DEFAULT_CLEANUP_ATTEMPTS,
  retryDelayMs = DEFAULT_CLEANUP_RETRY_DELAY_MS,
  sleep = delay
} = {}) {
  let lastError;
  for (let attempt = 1; attempt <= attempts; attempt++) {
    try {
      await remove(directory);
      return { removed: true, attempts: attempt };
    } catch (error) {
      lastError = error;
      if (attempt < attempts) await sleep(retryDelayMs);
    }
  }
  return { removed: false, attempts, error: lastError };
}

// Builds the warning text for a failed temporary-directory removal. `verificationPassed`
// must be true only when the browser verification completed with no failures; then the
// warning states explicitly that the test outcome is unaffected.
export function describeCleanupWarning({ directory, cleanup, verificationPassed, githubActions = false }) {
  const reason = cleanup.error instanceof Error ? cleanup.error.message : String(cleanup.error);
  const scope = verificationPassed
    ? 'Browser verification passed; this is a cleanup-only warning and does not change the test result.'
    : 'Browser verification did not pass; this cleanup warning is not the cause of that failure.';
  const message = `Could not remove Edge profile ${directory} after ${cleanup.attempts} attempts: ${reason}. ${scope}`;
  return githubActions ? `::warning title=Browser temporary-directory cleanup::${message}` : `WARNING: ${message}`;
}
