export const UNAVAILABLE: 'unavailable';

export function parseCargoPackageVersion(text: string | null | undefined): string;

export function shortGitCommit(value: unknown): string;

export function readRendererWasmProvenance(manifest: unknown): {
  wasmBinarySha256: string;
  wasmSourceDigest: string;
};

export function resolveFrontendProvenance(options: {
  env?: Record<string, string | undefined>;
  webRoot: string;
  readText?: (path: string) => string | null;
  readCommit?: (cwd: string) => string | null;
}): { rendererVersion: string; gitShortSha: string };
