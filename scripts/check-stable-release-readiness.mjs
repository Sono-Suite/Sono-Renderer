import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const repositoryRoot = resolve(fileURLToPath(new URL('../', import.meta.url)));
const conformance = await readFile(resolve(repositoryRoot, 'docs/CONFORMANCE.md'), 'utf8');
const start = conformance.indexOf('| Domain | Version/scope | Status | Current evidence and remaining work |');
const end = conformance.indexOf('\n## Sonolus 1.1.5 reference-client checkpoint', start);
if (start < 0 || end < 0) throw new Error('Could not locate the authoritative current behavior coverage matrix.');

const rows = conformance.slice(start, end).split(/\r?\n/)
  .filter((line) => line.startsWith('|'))
  .slice(2)
  .map((line) => {
    const columns = line.split('|').slice(1, -1).map((column) => column.trim());
    return { domain: columns[0], status: columns[2]?.replaceAll('`', '') };
  })
  .filter(({ domain, status }) => domain && status);
const incomplete = rows.filter(({ status }) => !['VERIFIED', 'NOT APPLICABLE'].includes(status));
if (!rows.length || incomplete.length) {
  const detail = incomplete.map(({ domain, status }) => `${domain}: ${status}`).join('\n');
  throw new Error(`Stable release is blocked until every applicable matrix row is VERIFIED.\n${detail}`);
}
console.log(`Stable release readiness passed for ${rows.length} conformance matrix rows.`);
