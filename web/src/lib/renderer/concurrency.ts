/**
 * Runs an async worker over `items` with at most `limit` concurrent invocations.
 * Results are returned in the exact input order.
 * Stops dispatching new items on the first error or abort signal.
 */
export async function mapWithConcurrency<T, R>(
  items: readonly T[],
  limit: number,
  worker: (item: T, index: number) => Promise<R>,
  signal?: AbortSignal,
): Promise<R[]> {
  if (items.length === 0) return [];
  const concurrency = Math.max(1, Math.min(Math.floor(limit), items.length));
  const results = new Array<R>(items.length);
  let nextIndex = 0;
  let failed = false;
  let firstError: unknown;

  const runWorker = async () => {
    while (!failed) {
      if (signal?.aborted) {
        failed = true;
        firstError = signal.reason ?? new Error('Aborted');
        return;
      }
      const index = nextIndex++;
      if (index >= items.length) return;
      try {
        results[index] = await worker(items[index], index);
      } catch (error) {
        if (!failed) {
          failed = true;
          firstError = error;
        }
        return;
      }
    }
  };

  await Promise.all(Array.from({ length: concurrency }, () => runWorker()));
  if (failed) throw firstError;
  signal?.throwIfAborted();
  return results;
}
