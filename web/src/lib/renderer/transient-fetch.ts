/**
 * Retries an operation that failed with a network-level `TypeError` (for example Chromium's
 * "Failed to fetch" when a reused keep-alive socket is closed by the server just as the request
 * is sent). HTTP status errors and aborts are never retried: they are not transient transport faults.
 */
export type TransientRetryOptions = {
  /** Total attempts including the first one. */
  attempts?: number;
  /** Delay before each retry, in milliseconds. Its length bounds the retries when `attempts` is larger. */
  delaysMs?: readonly number[];
  signal?: AbortSignal;
  onRetry?: (attempt: number, error: unknown) => void;
  /** Injected for tests; defaults to a real timer that honours `signal`. */
  wait?: (ms: number, signal?: AbortSignal) => Promise<void>;
};

export const DEFAULT_TRANSIENT_RETRY_DELAYS_MS: readonly number[] = [150, 400];

export function isTransientNetworkError(error: unknown): boolean {
  return error instanceof TypeError;
}

function defaultWait(ms: number, signal?: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal?.aborted) { reject(signal.reason ?? new DOMException('Aborted', 'AbortError')); return; }
    const onAbort = () => { clearTimeout(timer); reject(signal?.reason ?? new DOMException('Aborted', 'AbortError')); };
    const timer = setTimeout(() => { signal?.removeEventListener('abort', onAbort); resolve(); }, ms);
    signal?.addEventListener('abort', onAbort, { once: true });
  });
}

export async function retryTransientNetworkError<T>(operation: () => Promise<T>, options: TransientRetryOptions = {}): Promise<T> {
  const delays = options.delaysMs ?? DEFAULT_TRANSIENT_RETRY_DELAYS_MS;
  const attempts = Math.max(1, Math.min(options.attempts ?? delays.length + 1, delays.length + 1));
  const wait = options.wait ?? defaultWait;
  for (let attempt = 1; ; attempt++) {
    try {
      return await operation();
    } catch (error) {
      if (attempt >= attempts || !isTransientNetworkError(error) || options.signal?.aborted) throw error;
      options.onRetry?.(attempt, error);
      await wait(delays[attempt - 1], options.signal);
    }
  }
}
