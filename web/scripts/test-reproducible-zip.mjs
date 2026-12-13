import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const helperUrl = new URL('./reproducible-zip.mjs', import.meta.url).href;
const code = `
  import { createHash } from 'node:crypto';
  import { zipSync } from 'fflate';
  import { REPRODUCIBLE_ZIP_MTIME } from ${JSON.stringify(helperUrl)};
  const archive = zipSync({ fixture: new Uint8Array([1, 2, 3]) }, { level: 6, mtime: REPRODUCIBLE_ZIP_MTIME });
  console.log(createHash('sha256').update(archive).digest('hex'));
`;
const hashes = ['UTC', 'America/New_York'].map((timezone) => {
  const result = spawnSync(process.execPath, ['--input-type=module', '--eval', code], {
    cwd: fileURLToPath(new URL('../', import.meta.url)),
    encoding: 'utf8',
    env: { ...process.env, TZ: timezone },
  });
  if (result.status !== 0) throw new Error(`ZIP reproducibility probe failed in ${timezone}: ${result.stderr}`);
  return result.stdout.trim();
});

if (hashes[0] !== hashes[1]) throw new Error(`ZIP bytes differ between UTC and America/New_York: ${hashes.join(' vs ')}`);
console.log(`Reproducible ZIP timestamp verified across UTC and America/New_York (${hashes[0]}).`);
