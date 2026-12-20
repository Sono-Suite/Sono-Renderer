import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { resolve } from 'node:path';
import { unzipSync } from 'fflate';

const webRoot = resolve(fileURLToPath(new URL('../', import.meta.url)));
const directory = resolve(process.argv[2] ?? resolve(webRoot, 'static/presentation'));
const manifest = JSON.parse(await readFile(resolve(directory, 'manifest.json'), 'utf8'));
const archive = await readFile(resolve(directory, manifest.archive));
const digest = createHash('sha256').update(archive).digest('hex');
if (archive.byteLength !== manifest.archive_bytes || digest !== manifest.archive_sha256) {
  throw new Error(`Presentation archive failed pinned size/SHA-256 validation: ${digest}`);
}
const files = unzipSync(archive);
const packageManifestBytes = files['assets/presentation-pack.json'];
const profileBytes = files['assets/default.json'];
const assetTermsBytes = files[manifest.asset_terms_entry];
if (!packageManifestBytes || !profileBytes || !assetTermsBytes) throw new Error('Presentation archive is missing its manifest, sibling default profile, or separate asset terms.');
const assetTermsDigest = createHash('sha256').update(assetTermsBytes).digest('hex');
if (assetTermsDigest !== manifest.asset_terms_sha256) throw new Error(`Presentation asset terms SHA-256 mismatch: ${assetTermsDigest}`);
const packageManifest = JSON.parse(new TextDecoder().decode(packageManifestBytes));
if (
  packageManifest.format !== manifest.contents.format ||
  packageManifest.schema_version !== manifest.contents.schema_version ||
  packageManifest.id !== manifest.id ||
  packageManifest.assets?.length !== manifest.contents.assets ||
  Object.entries(manifest.contents.kinds).some(([kind, count]) => packageManifest.assets.filter((asset) => asset.kind === kind).length !== count) ||
  Object.keys(files).length !== manifest.contents.archive_entries
) throw new Error('Presentation archive contents differ from the pinned manifest.');
JSON.parse(new TextDecoder().decode(profileBytes));
console.log(`Verified ${manifest.id}: ${manifest.archive_bytes} bytes, SHA-256 ${digest}, ${packageManifest.assets.length} assets, asset terms SHA-256 ${assetTermsDigest}.`);
