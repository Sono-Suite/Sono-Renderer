import { serverInfoSchema, type SonoServerInfo } from '../types/sono-server.ts';

export class SonoApiError extends Error {
  readonly kind: 'configuration' | 'http' | 'network' | 'timeout' | 'response';
  readonly status?: number;

  constructor(
    kind: SonoApiError['kind'],
    message: string,
    status?: number,
    options?: ErrorOptions
  ) {
    super(message, options);
    this.name = 'SonoApiError';
    this.kind = kind;
    this.status = status;
  }
}

export interface SonoClientOptions {
  baseUrl: string;
  fetch?: typeof globalThis.fetch;
  timeoutMs?: number;
}

export function createSonoClient(options: SonoClientOptions) {
  const requestFetch = options.fetch ?? globalThis.fetch;
  const timeoutMs = options.timeoutMs ?? 10000;
  const baseUrl = options.baseUrl.trim();
  if (!Number.isFinite(timeoutMs) || timeoutMs <= 0) {
    throw new SonoApiError('configuration', 'Request timeout must be positive.');
  }
  // A root-relative browser path or an absolute HTTP(S) service URL.
  if (!/^\/(?!\/)/.test(baseUrl) && !/^https?:\/\//.test(baseUrl)) {
    throw new SonoApiError('configuration', 'Backend URL must be HTTP(S) or root-relative.');
  }
  const parsed = new URL(baseUrl, 'http://validation.invalid');
  if (parsed.search || parsed.hash || parsed.username || parsed.password) {
    throw new SonoApiError('configuration', 'Backend URL must not contain credentials, query, or fragment.');
  }
  const endpoint = `${baseUrl.replace(/\/+$/, '')}/sonolus/info`;

  return {
    async getServerInfo(): Promise<SonoServerInfo> {
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), timeoutMs);
      try {
        const response = await requestFetch(endpoint, {
          headers: { Accept: 'application/json' },
          signal: controller.signal,
          redirect: 'error'
        });
        if (!response.ok) {
          throw new SonoApiError('http', 'Sono-Server returned an unsuccessful response.', response.status);
        }
        try {
          return serverInfoSchema.parse(await response.json());
        } catch (cause) {
          if (controller.signal.aborted) throw cause;
          throw new SonoApiError('response', 'Sono-Server returned invalid server information.', undefined, { cause });
        }
      } catch (cause) {
        if (controller.signal.aborted) {
          throw new SonoApiError('timeout', 'Sono-Server request timed out.', undefined, { cause });
        }
        if (cause instanceof SonoApiError) throw cause;
        throw new SonoApiError('network', 'Could not reach Sono-Server.', undefined, { cause });
      } finally {
        clearTimeout(timer);
      }
    }
  };
}
