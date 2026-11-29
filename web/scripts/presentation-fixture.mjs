// Package existing read-only desktop assets for browser verification. ZIP uses
// only Node's built-in deflate/CRC implementation; builds don't need upstream.
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { crc32, deflateRawSync } from 'node:zlib';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
const web = fileURLToPath(new URL('../', import.meta.url));
const upstream = path.resolve(web, '..');
const assetRoot = path.join(upstream, 'assets');
const pack = JSON.parse(readFileSync(path.join(assetRoot, 'presentation-pack.json'), 'utf8'));
const profile = { ...JSON.parse(readFileSync(path.join(upstream, 'ui-profiles/default.json'), 'utf8')), asset_pack: 'presentation-pack.json', asset_root: null, animate_score_count: true };
const entries = new Map(pack.assets.map((entry) => [entry.id, entry]));
const sources = new Set();
for (const reference of Object.values(profile.assets)) {
  if (!reference.startsWith('pack://')) throw new Error('Expected pack references in the desktop HUD fixture.');
  const entry = entries.get(reference.slice(7).split('@')[0]);
  if (['image', 'sprite', 'glyph'].includes(entry.kind)) {
    sources.add(entry.source);
    for (const variant of entry.variants ?? []) sources.add(variant.source);
  }
}
const files = new Map([['presentation-pack.json', Buffer.from(JSON.stringify(pack))], ['ui-profile.json', Buffer.from(JSON.stringify(profile))]]);
for (const source of sources) {
  const file = path.resolve(assetRoot, source);
  if (!file.startsWith(assetRoot + path.sep)) throw new Error('Source escaped the read-only assets directory.');
  files.set(source.replaceAll('\\', '/'), readFileSync(file));
}
const locals = [], central = [];
let offset = 0, centralBytes = 0;
for (const [filename, bytes] of files) {
  const name = Buffer.from(filename), compressed = deflateRawSync(bytes), checksum = crc32(bytes);
  const local = Buffer.alloc(30);
  local.writeUInt32LE(0x04034b50); local.writeUInt16LE(20, 4); local.writeUInt16LE(0x800, 6); local.writeUInt16LE(8, 8); local.writeUInt32LE(checksum, 14); local.writeUInt32LE(compressed.length, 18); local.writeUInt32LE(bytes.length, 22); local.writeUInt16LE(name.length, 26);
  locals.push(local, name, compressed);
  const index = Buffer.alloc(46);
  index.writeUInt32LE(0x02014b50); index.writeUInt16LE(20, 4); index.writeUInt16LE(20, 6); index.writeUInt16LE(0x800, 8); index.writeUInt16LE(8, 10); index.writeUInt32LE(checksum, 16); index.writeUInt32LE(compressed.length, 20); index.writeUInt32LE(bytes.length, 24); index.writeUInt16LE(name.length, 28); index.writeUInt32LE(offset, 42);
  central.push(index, name); centralBytes += 46 + name.length;
  offset += 30 + name.length + compressed.length;
}
const end = Buffer.alloc(22);
end.writeUInt32LE(0x06054b50); end.writeUInt16LE(files.size, 8); end.writeUInt16LE(files.size, 10); end.writeUInt32LE(centralBytes, 12); end.writeUInt32LE(offset, 16);
mkdirSync(path.join(web, 'artifacts'), { recursive: true });
const output = path.join(web, 'artifacts/horizon-presentation.zip');
const bytes = Buffer.concat([...locals, ...central, end]);
writeFileSync(output, bytes);
console.log(JSON.stringify({ output, images: sources.size, bytes: bytes.length }));
