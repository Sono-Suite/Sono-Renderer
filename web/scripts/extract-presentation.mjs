// Maintenance helper: extract audited portable portions from a supplied upstream
// checkout. Builds do not invoke this script or depend on that checkout.
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const root = fileURLToPath(new URL('../', import.meta.url));
const upstream = path.resolve(process.argv[2] ?? path.join(root, '..'));
const destination = path.join(root, 'crates/renderer-core/src/upstream');
const read = (name) => readFileSync(path.join(upstream, 'src', name), 'utf8').replaceAll('\r\n', '\n');
let ui = read('render_ui.rs').split('#[cfg(test)]\nmod tests')[0];
if (existsSync(path.join(destination, 'render_ui.rs'))) throw new Error('Refusing to overwrite an existing browser compositor. Review upstream changes manually.');
// Count braces after masking strings and comments; retained code is copied
// verbatim. Only filesystem/editor import methods are excluded.
function removeFunction(source, name) {
  const expression = new RegExp(`^\\s*(?:pub(?:\\([^)]*\\))?\\s+)?fn ${name}\\b`, 'm');
  const match = expression.exec(source);
  if (!match) throw new Error(`Missing upstream function ${name}`);
  const open = source.indexOf('{', match.index);
  let depth = 1, index = open + 1;
  while (depth && index < source.length) {
    if (source.startsWith('//', index)) { index = source.indexOf('\n', index); continue; }
    if (source.startsWith('/*', index)) { const end = source.indexOf('*/', index + 2); index = end + 2; continue; }
    if (source[index] === '"') {
      index++;
      while (index < source.length) { if (source[index] === '\\') index += 2; else if (source[index++] === '"') break; }
      continue;
    }
    if (source[index] === '{') depth++;
    if (source[index] === '}') depth--;
    index++;
  }
  if (depth) throw new Error(`Unbalanced upstream function ${name}`);
  return source.slice(0, match.index) + '\n' + source.slice(index);
}
for (const name of ['validate_ui_import_image', 'relativize_config_resources', 'asset_path_for_manifest', 'load_profile', 'load_profile_for_repair', 'save_profile', 'import_asset_pack', 'load_external_data', 'prepare_external_data']) ui = removeFunction(ui, name);
ui = ui.replace('crate::store_paths::application_resource_root()', 'PathBuf::new()').replace('../ui-profiles/default.json', '../../resources/default-ui.json');
ui += `
impl RendererUiConfig {
    pub fn set_browser_data(&mut self, assets: BTreeMap<String, Arc<UiBitmap>>, mut events: Vec<UiGameplayEvent>) -> Result<()> {
        if events.len() > 200_000 || events.iter().any(|event| !event.time.is_finite() || event.time < 0.0 || event.event.trim().is_empty() || event.payload.values().any(|v| !v.is_finite())) {
            bail!("invalid browser gameplay event track");
        }
        events.sort_by(|a, b| a.time.total_cmp(&b.time));
        self.loaded_assets = assets;
        self.loaded_events = events;
        self.external_data_loaded = true;
        self.validate()
    }
}
`;
writeFileSync(path.join(destination, 'render_ui.rs'), '// Copied from Sono-Renderer src/render_ui.rs (AGPL-3.0-or-later; see LICENSE and LICENSE-EXCEPTIONS.md). Browser loading adaptations described in UPSTREAM.md.\n' + ui);
writeFileSync(path.join(destination, 'sono_overlay_scoring.rs'), '// Sono-Renderer scoring replacement accepted at pre-rewrite b109e86.\n' + read('sono_overlay_scoring.rs').split('#[cfg(test)]\nmod tests')[0]);
const pack = read('presentation_assets.rs');
const types = pack.slice(pack.indexOf('pub const ASSET_PACK_FORMAT'), pack.indexOf('#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]\npub struct InspectedPresentationAsset'));
writeFileSync(path.join(destination, 'presentation_assets.rs'), '// Copied presentation pack schema types from Sono-Renderer (AGPL-3.0-or-later; see LICENSE and LICENSE-EXCEPTIONS.md). Browser resolution is in browser_presentation.rs.\nuse serde::{Deserialize, Serialize};\nuse serde_json::Value;\nuse std::{collections::BTreeMap, path::PathBuf};\n' + types);
mkdirSync(path.join(root, 'crates/renderer-core/resources'), { recursive: true });
writeFileSync(path.join(root, 'crates/renderer-core/resources/default-ui.json'), readFileSync(path.join(upstream, 'ui-profiles/default.json')));
