/**
 * Registry of slow actions the UI is waiting on. Each entry is keyed by the control that owns it
 * ("level", "render", "export"...), so a spinner can sit next to the control that started the work.
 * A task can be marked blocking when it runs on the main thread: its spinner is shown at once,
 * because the page can only paint it before the blocking call starts.
 */
import { writable, type Readable } from 'svelte/store';

export type LoadingEntry = { readonly message: string; readonly blocking: boolean };
export type LoadingMap = Readonly<Record<string, LoadingEntry | undefined>>;

export type LoadingTasks = {
  /** Current entries by key. Read with `$loading[key]` in a component. */
  readonly subscribe: Readable<LoadingMap>['subscribe'];
  /** Start a task under `key`; the returned function ends it. Ending twice is harmless. */
  begin(key: string, message: string, options?: { blocking?: boolean }): () => void;
  /** Change the message of a running task, e.g. to name the step it is on. Does nothing if the key is idle. */
  update(key: string, message: string): void;
  /** Run `task` under `key`, clearing the entry on success, failure or rejection. */
  run<T>(key: string, message: string, task: () => T | Promise<T>, options?: { blocking?: boolean }): Promise<T>;
};

/** Resolves after the browser has had a chance to paint the current DOM. */
export function nextPaint(): Promise<void> {
  if (typeof requestAnimationFrame !== 'function') return new Promise((resolve) => setTimeout(resolve, 0));
  return new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve, 0)));
}

export function createLoadingTasks(paint: () => Promise<void> = nextPaint): LoadingTasks {
  const store = writable<LoadingMap>({});
  const counts = new Map<string, number>();
  let entries: Record<string, LoadingEntry | undefined> = {};

  function publish(key: string, entry: LoadingEntry | undefined) {
    entries = { ...entries, [key]: entry };
    store.set(entries);
  }

  function begin(key: string, message: string, options: { blocking?: boolean } = {}): () => void {
    counts.set(key, (counts.get(key) ?? 0) + 1);
    publish(key, { message, blocking: options.blocking === true });
    let ended = false;
    return () => {
      if (ended) return;
      ended = true;
      const left = (counts.get(key) ?? 1) - 1;
      if (left > 0) {
        counts.set(key, left);
      } else {
        counts.delete(key);
        publish(key, undefined);
      }
    };
  }

  async function run<T>(key: string, message: string, task: () => T | Promise<T>, options: { blocking?: boolean } = {}): Promise<T> {
    const end = begin(key, message, options);
    try {
      // A blocking task must be painted first, or its spinner would never appear.
      if (options.blocking) await paint();
      return await task();
    } finally {
      end();
    }
  }

  function update(key: string, message: string) {
    const current = entries[key];
    if (current && current.message !== message) publish(key, { message, blocking: current.blocking });
  }

  return { subscribe: store.subscribe, begin, update, run };
}
