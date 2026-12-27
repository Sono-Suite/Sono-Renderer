import type { EventEmitter } from 'node:events';

export interface ChildHandle extends EventEmitter {
  pid?: number;
  exitCode: number | null;
  signalCode: string | null;
  kill(): boolean;
}

export interface CleanupResult {
  removed: boolean;
  attempts: number;
  error?: unknown;
}

export const DEFAULT_CLEANUP_ATTEMPTS: number;
export const DEFAULT_CLEANUP_RETRY_DELAY_MS: number;
export function waitForChildExit(child: ChildHandle, timeoutMs?: number): Promise<boolean>;
export function killProcessTreeWindows(pid: number): Promise<boolean>;
export function stopBrowserProcess(child: ChildHandle, options?: {
  platform?: string;
  killTree?: (pid: number) => Promise<boolean>;
  timeoutMs?: number;
}): Promise<boolean>;
export function removeTemporaryDirectory(directory: string, options?: {
  remove?: (target: string) => Promise<void>;
  attempts?: number;
  retryDelayMs?: number;
  sleep?: (ms: number) => Promise<unknown>;
}): Promise<CleanupResult>;
export function describeCleanupWarning(options: {
  directory: string;
  cleanup: CleanupResult;
  verificationPassed: boolean;
  githubActions?: boolean;
}): string;
