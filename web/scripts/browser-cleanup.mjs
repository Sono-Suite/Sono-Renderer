// Shared cleanup for browser harnesses. Windows keeps a profile locked until
// every browser child process has exited, so removal waits for the exit and
// retries. A removal that still fails is reported as a warning: the check's own
// result is not changed by cleanup.
import { rmSync } from 'node:fs';

const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Stop a child process we started and wait (bounded) until it has exited. */
export async function stopBrowser(child, exitPromise, timeoutMs = 10000) {
  if (child.exitCode === null && child.signalCode === null) child.kill();
  await Promise.race([exitPromise ?? new Promise((resolve) => child.once('exit', resolve)), delay(timeoutMs)]);
  return child.exitCode !== null || child.signalCode !== null;
}

/** Remove a temporary directory, retrying while locks clear. Returns false and warns on failure. */
export async function removeTempDirectory(directory, label = directory) {
  try {
    rmSync(directory, { recursive: true, force: true, maxRetries: 40, retryDelay: 250 });
    return true;
  } catch (error) {
    console.warn(`[cleanup] warning: could not remove ${label} (${error.code ?? error.message}). It is left for manual removal; the check result is unchanged.`);
    return false;
  }
}
