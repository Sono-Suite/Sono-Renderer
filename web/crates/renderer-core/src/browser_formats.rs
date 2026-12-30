//! Bounded in-memory readers for browser-selected Sonolus package bytes.

use crate::formats::{
    self, BackgroundAssets, BackgroundConfiguration, BackgroundData, EngineMetadata, EnginePackage,
    ParticleAssets, ParticleValidationMode, SkinAssets, SkinSpriteAsset,
};
use crate::watch::WatchData;
use anyhow::{anyhow, bail, ensure, Context, Result};
use flate2::read::GzDecoder;
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::io::{Cursor, Read, Seek};
use std::sync::{Arc, Mutex, OnceLock};
use zip::ZipArchive;

const MAX_ARCHIVE_BYTES: usize = 256 * 1024 * 1024;
const MAX_MEMBER_BYTES: usize = 64 * 1024 * 1024;
const MAX_DECODED_BYTES: usize = 128 * 1024 * 1024;
const MAX_ARCHIVE_MEMBERS: usize = 100_000;
const BROWSER_SKIN_CACHE_MAX_ENTRIES: usize = 4;
const BROWSER_SKIN_CACHE_MAX_BYTES: usize = 256 * 1024 * 1024;

struct CachedSkin {
    assets: Arc<SkinAssets>,
    bytes: usize,
    last_used: u64,
}

#[derive(Default)]
struct SkinDecodeCache {
    entries: std::collections::HashMap<(String, [u8; 20]), CachedSkin>,
    retained_bytes: usize,
    clock: u64,
}

impl SkinDecodeCache {
    fn get(&mut self, key: &(String, [u8; 20])) -> Option<Arc<SkinAssets>> {
        self.clock = self.clock.wrapping_add(1);
        let tick = self.clock;
        let entry = self.entries.get_mut(key)?;
        entry.last_used = tick;
        Some(Arc::clone(&entry.assets))
    }

    fn insert(&mut self, key: (String, [u8; 20]), assets: Arc<SkinAssets>) {
        let bytes = assets.rgba.len();
        if bytes > BROWSER_SKIN_CACHE_MAX_BYTES {
            return;
        }
        while self.entries.len() >= BROWSER_SKIN_CACHE_MAX_ENTRIES
            || self.retained_bytes.saturating_add(bytes) > BROWSER_SKIN_CACHE_MAX_BYTES
        {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.retained_bytes = self.retained_bytes.saturating_sub(removed.bytes);
            }
        }
        self.clock = self.clock.wrapping_add(1);
        self.retained_bytes = self.retained_bytes.saturating_add(bytes);
        self.entries.insert(
            key,
            CachedSkin {
                assets,
                bytes,
                last_used: self.clock,
            },
        );
    }
}

static DECODED_SKINS: OnceLock<Mutex<SkinDecodeCache>> = OnceLock::new();

pub(crate) struct BrowserAssets {
    pub skin: Arc<SkinAssets>,
    pub background: Option<BackgroundAssets>,
    pub effects: Option<formats::EffectAssets>,
    pub particles: Option<ParticleAssets>,
}

pub(crate) fn load_engine(bytes: &[u8]) -> Result<EnginePackage> {
    check_input_size(bytes, "engine package")?;
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).context("engine package is not a ZIP archive")?;
    check_archive_count(&archive, "engine package")?;

    let metadata: EngineMetadata = serde_json::from_slice(&required_member(
        &mut archive,
        &["engine.json", "item.json"],
        "engine metadata",
    )?)
    .context("decoding engine metadata")?;
    let configuration = serde_json::from_slice(&required_member(
        &mut archive,
        &["EngineConfiguration", "configuration"],
        "EngineConfiguration",
    )?)
    .context("decoding EngineConfiguration")?;
    let rom =
        optional_member(&mut archive, &["EngineRom", "rom"], "Engine Rom")?.unwrap_or_default();
    let play = optional_member(
        &mut archive,
        &["EnginePlayData", "playData", "play_data"],
        "EnginePlayData",
    )?
    .map(|bytes| serde_json::from_slice(&bytes).context("decoding EnginePlayData"))
    .transpose()?;
    let watch_value: Value = serde_json::from_slice(&required_member(
        &mut archive,
        &["EngineWatchData", "watchData", "watch_data"],
        "EngineWatchData",
    )?)
    .context("decoding EngineWatchData")?;
    let watch: WatchData =
        serde_json::from_value(watch_value).context("validating EngineWatchData")?;

    Ok(EnginePackage {
        root: std::path::PathBuf::new(),
        metadata,
        configuration,
        rom,
        play,
        watch,
    })
}

pub(crate) fn load_level(bytes: &[u8]) -> Result<formats::LevelData> {
    check_input_size(bytes, "level input")?;
    if bytes.starts_with(b"PK\x03\x04") {
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .context("level package is not a valid ZIP archive")?;
        check_archive_count(&archive, "level package")?;
        let data = required_member(
            &mut archive,
            &["level.data", "data", "LevelData"],
            "LevelData",
        )?;
        let mut level: formats::LevelData = serde_json::from_slice(&decode_payload(data)?)
            .context("decoding packaged LevelData")?;
        if let Some(metadata) = optional_member(&mut archive, &["item.json"], "level metadata")? {
            level.metadata =
                Some(serde_json::from_slice(&metadata).context("decoding level metadata")?);
        }
        Ok(level)
    } else {
        let payload = decode_payload(bytes.to_vec())?;
        serde_json::from_slice(&payload).context("decoding LevelData JSON")
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn load_resources(
    engine: &EnginePackage,
    bytes: &[u8],
    skin_name_override: Option<&str>,
) -> Result<BrowserAssets> {
    load_resources_with_nse_skin(engine, bytes, skin_name_override, None)
}

/// Wire value that means "load nothing for this category". An empty string
/// means the engine metadata default; any other value is an item name.
pub(crate) const NONE_CHOICE: &str = "none";

/// Wire value that means "load this category from the bundled Next SEKAI defaults archive". The NUL
/// prefix cannot appear in a ZIP item name taken from the archive, so it never collides with an item.
pub(crate) const BUNDLED_CHOICE: &str = "\u{0}next-sekai-default";

/// How one resource category is chosen for a single resource load.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ResourceChoice<'a> {
    /// Use the name the engine metadata declares (absent from the request).
    #[default]
    EngineDefault,
    /// Load nothing for this category (explicit "none").
    Nothing,
    /// Load this named item from the archive.
    Named(&'a str),
    /// Load the engine default item from the bundled Next SEKAI defaults archive instead.
    Bundled,
}

impl<'a> ResourceChoice<'a> {
    pub(crate) fn from_wire(value: &'a str) -> Self {
        match value {
            "" => Self::EngineDefault,
            NONE_CHOICE => Self::Nothing,
            BUNDLED_CHOICE => Self::Bundled,
            name => Self::Named(name),
        }
    }
}

/// Per-category resource choices for one archive load.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ResourceSelection<'a> {
    pub(crate) skin: ResourceChoice<'a>,
    pub(crate) background: ResourceChoice<'a>,
    pub(crate) effect: ResourceChoice<'a>,
    pub(crate) particle: ResourceChoice<'a>,
}

impl<'a> ResourceSelection<'a> {
    pub(crate) fn from_wire(
        skin: &'a str,
        background: &'a str,
        effect: &'a str,
        particle: &'a str,
    ) -> Self {
        Self {
            skin: ResourceChoice::from_wire(skin),
            background: ResourceChoice::from_wire(background),
            effect: ResourceChoice::from_wire(effect),
            particle: ResourceChoice::from_wire(particle),
        }
    }
}

pub(crate) fn load_resources_with_nse_skin(
    engine: &EnginePackage,
    bytes: &[u8],
    skin_name_override: Option<&str>,
    bundled_nse_skin: Option<&Arc<SkinAssets>>,
) -> Result<BrowserAssets> {
    let skin = match skin_name_override.filter(|name| !name.is_empty()) {
        Some(name) => ResourceChoice::Named(name),
        None => ResourceChoice::EngineDefault,
    };
    load_resources_selected(
        engine,
        bytes,
        ResourceSelection {
            skin,
            ..ResourceSelection::default()
        },
        bundled_nse_skin,
    )
}

pub(crate) fn load_resources_selected(
    engine: &EnginePackage,
    bytes: &[u8],
    selection: ResourceSelection<'_>,
    bundled_nse_skin: Option<&Arc<SkinAssets>>,
) -> Result<BrowserAssets> {
    load_resources_selected_with_defaults(engine, bytes, selection, bundled_nse_skin, None)
}

/// Checks that bytes are a ZIP archive small enough to load as the bundled Next SEKAI defaults.
pub(crate) fn validate_bundled_defaults(bytes: &[u8]) -> Result<()> {
    check_input_size(bytes, "Next SEKAI defaults archive")?;
    ZipArchive::new(Cursor::new(bytes)).context("Next SEKAI defaults is not a valid ZIP archive")?;
    Ok(())
}

/// The bundled Next SEKAI defaults: the archive, and the item names the bundled Next SEKAI engine declares.
/// Names come from the bundled engine, never from whichever engine is selected.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BundledDefaults<'a> {
    pub(crate) archive: &'a [u8],
    pub(crate) engine_names: &'a [(String, String)],
}

/// Item names of one category in a resource archive, from `sonolus/<category>/<name>` entries.
fn archive_item_names<R: Read + Seek>(archive: &ZipArchive<R>, category: &str) -> Vec<String> {
    let prefix = format!("sonolus/{category}/");
    let mut names: Vec<String> = archive
        .file_names()
        .filter_map(|entry| entry.strip_prefix(&prefix))
        .filter(|item| !item.is_empty() && !item.contains('/') && *item != "list" && *item != "info")
        .map(str::to_owned)
        .collect();
    names.sort();
    names.dedup();
    names
}

/// The item a "Next SEKAI default" choice loads from the bundled defaults archive: the bundled Next SEKAI
/// engine's default when the archive has it, otherwise the archive's only item of that category.
fn bundled_item_name<R: Read + Seek>(
    defaults: &BundledDefaults<'_>,
    archive: &ZipArchive<R>,
    category: &str,
) -> Result<String> {
    let items = archive_item_names(archive, category);
    let engine_default = defaults
        .engine_names
        .iter()
        .find(|(name_category, _)| name_category == category)
        .map(|(_, name)| name.as_str());
    if let Some(name) = engine_default {
        if items.iter().any(|item| item == name) {
            return Ok(name.to_owned());
        }
    }
    match items.as_slice() {
        [only] => Ok(only.clone()),
        _ => match engine_default {
            Some(name) => bail!(
                "the Next SEKAI default {category} {name:?} is missing from the Next SEKAI defaults archive"
            ),
            None => bail!(
                "the Next SEKAI defaults archive has no single {category} item to use as the Next SEKAI default"
            ),
        },
    }
}

/// Like `load_resources_selected`, and able to take categories from the bundled Next SEKAI defaults.
pub(crate) fn load_resources_selected_with_defaults(
    engine: &EnginePackage,
    bytes: &[u8],
    selection: ResourceSelection<'_>,
    bundled_nse_skin: Option<&Arc<SkinAssets>>,
    bundled: Option<BundledDefaults<'_>>,
) -> Result<BrowserAssets> {
    check_input_size(bytes, "resource archive")?;
    let defaults = engine.metadata.resource_defaults();
    let default_for = |category: &str| {
        defaults
            .iter()
            .find(|(name_category, _)| name_category == category)
            .map(|(_, name)| name.clone())
    };

    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .context("resource input is not a valid SCP ZIP archive")?;
    check_archive_count(&archive, "resource archive")?;

    let skin = match selection.skin {
        ResourceChoice::Bundled => Arc::clone(
            bundled_nse_skin
                .context("the pinned official Next SEKAI skin was not loaded or verified")?,
        ),
        ResourceChoice::Nothing => {
            bail!("a skin resource is required; choose a skin from the resource archive")
        }
        choice => {
            let skin_name = match choice {
                ResourceChoice::EngineDefault => selected_skin_name(engine, None)?,
                ResourceChoice::Named(name) => name.to_owned(),
                _ => unreachable!("handled above"),
            };
            let use_bundled_nse_skin = engine.metadata.is_next_sekai()
                && choice == ResourceChoice::EngineDefault
                && skin_name == formats::NEXT_SEKAI_SKIN_NAME;
            if use_bundled_nse_skin {
                Arc::clone(
                    bundled_nse_skin
                        .context("the pinned official Next SEKAI skin was not loaded or verified")?,
                )
            } else {
                Arc::new(load_skin(&mut archive, &skin_name)?)
            }
        }
    };

    let mut defaults_archive = match bundled {
        Some(bundled) => {
            validate_bundled_defaults(bundled.archive)?;
            Some((
                ZipArchive::new(Cursor::new(bundled.archive))
                    .context("Next SEKAI defaults is not a valid ZIP archive")?,
                bundled,
            ))
        }
        None => None,
    };
    let background = match selection.background {
        ResourceChoice::Bundled => {
            let (defaults_zip, bundled) = defaults_archive
                .as_mut()
                .context("the Next SEKAI defaults archive is not loaded")?;
            let name = bundled_item_name(bundled, defaults_zip, "backgrounds")?;
            Some(load_background(defaults_zip, &name)?)
        }
        choice => optional_resource_name(choice, default_for("backgrounds"))
            .map(|name| load_background(&mut archive, &name))
            .transpose()?,
    };
    let effects = match selection.effect {
        ResourceChoice::Bundled => {
            let (defaults_zip, bundled) = defaults_archive
                .as_mut()
                .context("the Next SEKAI defaults archive is not loaded")?;
            let name = bundled_item_name(bundled, defaults_zip, "effects")?;
            let loaded = load_effects(defaults_zip, &name)?;
            if loaded.is_none() {
                bail!("effects resource {name:?} is missing from the Next SEKAI defaults");
            }
            loaded
        }
        choice => match optional_resource_name(choice, default_for("effects")) {
            Some(name) => {
                let loaded = load_effects(&mut archive, &name)?;
                if loaded.is_none() && matches!(selection.effect, ResourceChoice::Named(_)) {
                    bail!("effects resource {name:?} is missing from SCP");
                }
                loaded
            }
            None => None,
        },
    };
    let particles = match selection.particle {
        ResourceChoice::Bundled => {
            let (defaults_zip, bundled) = defaults_archive
                .as_mut()
                .context("the Next SEKAI defaults archive is not loaded")?;
            let name = bundled_item_name(bundled, defaults_zip, "particles")?;
            Some(load_particles(defaults_zip, &name)?)
        }
        choice => optional_resource_name(choice, default_for("particles"))
            .map(|name| load_particles(&mut archive, &name))
            .transpose()?,
    };

    Ok(BrowserAssets {
        skin,
        background,
        effects,
        particles,
    })
}

/// Resolve an optional category: engine default, explicit nothing, or a named item.
fn optional_resource_name(choice: ResourceChoice<'_>, default: Option<String>) -> Option<String> {
    match choice {
        ResourceChoice::EngineDefault => default,
        ResourceChoice::Nothing => None,
        ResourceChoice::Named(name) => Some(name.to_owned()),
        // Handled by the caller, which reads the bundled defaults archive instead.
        ResourceChoice::Bundled => None,
    }
}

pub(crate) fn load_skin_archive(bytes: &[u8], name: &str) -> Result<Arc<SkinAssets>> {
    let key = (name.to_owned(), Sha1::digest(bytes).into());
    let cache = DECODED_SKINS.get_or_init(|| Mutex::new(SkinDecodeCache::default()));
    if let Some(assets) = cache
        .lock()
        .map_err(|_| anyhow!("browser skin decode cache lock poisoned"))?
        .get(&key)
    {
        return Ok(assets);
    }

    let assets = Arc::new(load_skin_archive_uncached(bytes, name)?);
    let mut cache = cache
        .lock()
        .map_err(|_| anyhow!("browser skin decode cache lock poisoned"))?;
    // Concurrent renderer sessions may decode the same archive at once. Keep
    // the first resident Arc and let all sessions share it.
    if let Some(cached) = cache.get(&key) {
        return Ok(cached);
    }
    cache.insert(key, Arc::clone(&assets));
    Ok(assets)
}

fn load_skin_archive_uncached(bytes: &[u8], name: &str) -> Result<SkinAssets> {
    check_input_size(bytes, "skin archive")?;
    let mut archive = ZipArchive::new(Cursor::new(bytes)).context("skin archive is not a ZIP")?;
    check_archive_count(&archive, "skin archive")?;
    load_skin(&mut archive, name)
}

fn selected_skin_name(engine: &EnginePackage, skin_name_override: Option<&str>) -> Result<String> {
    if let Some(name) = skin_name_override.filter(|name| !name.is_empty()) {
        return Ok(name.to_owned());
    }
    engine
        .metadata
        .resource_defaults()
        .into_iter()
        .find(|(category, _)| category == "skins")
        .map(|(_, name)| name)
        .context("engine metadata does not declare a default skin resource")
}

fn check_input_size(bytes: &[u8], label: &str) -> Result<()> {
    ensure!(
        bytes.len() <= MAX_ARCHIVE_BYTES,
        "{label} exceeds the {MAX_ARCHIVE_BYTES}-byte input limit"
    );
    Ok(())
}

fn check_archive_count<R: Read + Seek>(archive: &ZipArchive<R>, label: &str) -> Result<()> {
    ensure!(
        archive.len() <= MAX_ARCHIVE_MEMBERS,
        "{label} contains too many ZIP members"
    );
    Ok(())
}

fn read_index<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    index: usize,
    label: &str,
) -> Result<Vec<u8>> {
    let mut entry = archive
        .by_index(index)
        .with_context(|| format!("opening {label} ZIP member"))?;
    let name = entry.name().to_owned();
    let mut bytes = Vec::new();
    entry
        .by_ref()
        .take((MAX_MEMBER_BYTES as u64) + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("reading {label} ZIP member {name}"))?;
    ensure!(
        bytes.len() <= MAX_MEMBER_BYTES,
        "{label} ZIP member {name} exceeds the {MAX_MEMBER_BYTES}-byte limit"
    );
    Ok(bytes)
}

fn required_member<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    candidates: &[&str],
    label: &str,
) -> Result<Vec<u8>> {
    optional_member(archive, candidates, label)?
        .ok_or_else(|| anyhow!("{label} is missing from package"))
}

fn optional_member<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    candidates: &[&str],
    label: &str,
) -> Result<Option<Vec<u8>>> {
    let Some(index) = crate::zip_member::select_index(archive, candidates, label)? else {
        return Ok(None);
    };
    read_index(archive, index, label)
        .and_then(decode_payload)
        .map(Some)
}

fn decode_payload(bytes: Vec<u8>) -> Result<Vec<u8>> {
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        ensure!(
            bytes.len() <= MAX_DECODED_BYTES,
            "decoded payload exceeds the {MAX_DECODED_BYTES}-byte limit"
        );
        return Ok(bytes);
    }
    let mut decoder = GzDecoder::new(bytes.as_slice()).take((MAX_DECODED_BYTES as u64) + 1);
    let mut decoded = Vec::new();
    decoder
        .read_to_end(&mut decoded)
        .context("decompressing gzip payload")?;
    ensure!(
        decoded.len() <= MAX_DECODED_BYTES,
        "decompressed payload exceeds the {MAX_DECODED_BYTES}-byte limit"
    );
    Ok(decoded)
}

fn manifest<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    category: &str,
    name: &str,
) -> Result<Value> {
    let path = format!("sonolus/{category}/{name}");
    let mut bytes = Vec::new();
    archive
        .by_name(&path)
        .with_context(|| format!("{category} resource {name:?} is missing from SCP"))?
        .take((MAX_MEMBER_BYTES as u64) + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= MAX_MEMBER_BYTES,
        "resource manifest exceeds the input limit"
    );
    serde_json::from_slice(&bytes).with_context(|| format!("decoding {category} manifest {path}"))
}

fn hashed_blob<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    item: &Value,
    role: &str,
    kind: &str,
) -> Result<Vec<u8>> {
    let hash = item
        .get(role)
        .and_then(|value| value.get("hash"))
        .and_then(Value::as_str)
        .with_context(|| format!("{kind} manifest has no {role} hash"))?;
    ensure!(
        hash.len() == 40 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{kind} {role} hash is not a SHA-1 digest"
    );
    let path = format!("sonolus/repository/{hash}");
    let mut payload = Vec::new();
    archive
        .by_name(&path)
        .with_context(|| format!("{kind} {role} payload {path} is missing"))?
        .take((MAX_MEMBER_BYTES as u64) + 1)
        .read_to_end(&mut payload)?;
    ensure!(
        payload.len() <= MAX_MEMBER_BYTES,
        "{kind} {role} payload exceeds the input limit"
    );
    let actual = hex::encode(Sha1::digest(&payload));
    ensure!(
        actual == hash,
        "{kind} {role} payload digest does not match its manifest"
    );
    Ok(payload)
}

fn load_skin<R: Read + Seek>(archive: &mut ZipArchive<R>, name: &str) -> Result<SkinAssets> {
    let value = manifest(archive, "skins", name)?;
    let item = value.get("item").unwrap_or(&value);
    let data_bytes = hashed_blob(archive, item, "data", "skin")?;
    let texture = hashed_blob(archive, item, "texture", "skin")?;
    let data: Value =
        serde_json::from_slice(&decode_payload(data_bytes)?).context("decoding skin data JSON")?;
    let width = json_u32(&data, "width", "skin data")?;
    let height = json_u32(&data, "height", "skin data")?;
    let interpolation = data
        .get("interpolation")
        .and_then(Value::as_bool)
        .context("skin data has invalid interpolation flag")?;
    let entries = data
        .get("sprites")
        .and_then(Value::as_array)
        .context("skin data has no sprites array")?;
    let mut sprites = std::collections::BTreeMap::new();
    for (index, entry) in entries.iter().enumerate() {
        let sprite_name = entry
            .get("name")
            .and_then(Value::as_str)
            .with_context(|| format!("skin sprite {index} has no string name"))?;
        let x = json_u32(entry, "x", sprite_name)?;
        let y = json_u32(entry, "y", sprite_name)?;
        let sprite_width = json_u32(entry, "w", sprite_name)?;
        let sprite_height = json_u32(entry, "h", sprite_name)?;
        let end_x = x
            .checked_add(sprite_width)
            .context("skin sprite x range overflow")?;
        let end_y = y
            .checked_add(sprite_height)
            .context("skin sprite y range overflow")?;
        ensure!(
            sprite_width > 0 && sprite_height > 0 && end_x <= width && end_y <= height,
            "skin sprite {sprite_name:?} lies outside its atlas"
        );
        let sprite = SkinSpriteAsset {
            x,
            y,
            width: sprite_width,
            height: sprite_height,
            transform: formats::parse_skin_transform(entry.get("transform"), sprite_name)?,
        };
        ensure!(
            sprites.insert(sprite_name.to_owned(), sprite).is_none(),
            "skin contains duplicate sprite name {sprite_name:?}"
        );
    }
    let (texture_width, texture_height, rgba) = formats::decode_png_rgba(&texture)?;
    ensure!(
        texture_width == width && texture_height == height,
        "skin texture dimensions do not match SkinData"
    );
    Ok(SkinAssets {
        width,
        height,
        interpolation,
        rgba,
        sprites,
    })
}

fn load_background<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Result<BackgroundAssets> {
    let value = manifest(archive, "backgrounds", name)?;
    let item = value.get("item").unwrap_or(&value);
    let data: BackgroundData = serde_json::from_slice(&decode_payload(hashed_blob(
        archive,
        item,
        "data",
        "background",
    )?)?)
    .context("decoding BackgroundData JSON")?;
    let configuration: BackgroundConfiguration = serde_json::from_slice(&decode_payload(
        hashed_blob(archive, item, "configuration", "background")?,
    )?)
    .context("decoding BackgroundConfiguration JSON")?;
    ensure!(
        configuration.blur.is_finite() && (0.0..=1.0).contains(&configuration.blur),
        "background blur must be finite and between 0 and 1"
    );
    let image = hashed_blob(archive, item, "image", "background")?;
    let (width, height, rgba) = formats::decode_png_rgba(&image)?;
    let natural_aspect = f64::from(width) / f64::from(height);
    let _ = data.runtime_quad(1.0, natural_aspect)?;
    formats::parse_background_color(&data.color, false)?;
    formats::parse_background_color(&configuration.mask, true)?;
    Ok(BackgroundAssets {
        width,
        height,
        rgba,
        data,
        configuration,
    })
}

fn load_particles<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Result<ParticleAssets> {
    let value = manifest(archive, "particles", name)?;
    let item = value.get("item").unwrap_or(&value);
    let data = hashed_blob(archive, item, "data", "particle")?;
    let texture = hashed_blob(archive, item, "texture", "particle")?;
    formats::decode_particle_assets(name, &data, &texture, ParticleValidationMode::Permissive)
}

fn load_effects<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Result<Option<formats::EffectAssets>> {
    let manifest_path = format!("sonolus/effects/{name}");
    let mut manifest_bytes = Vec::new();
    match archive.by_name(&manifest_path) {
        Ok(mut entry) => {
            entry
                .by_ref()
                .take((MAX_MEMBER_BYTES as u64) + 1)
                .read_to_end(&mut manifest_bytes)
                .with_context(|| format!("reading effect manifest {manifest_path}"))?;
            ensure!(
                manifest_bytes.len() <= MAX_MEMBER_BYTES,
                "effect manifest exceeds the input limit"
            );
        }
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("reading effect manifest {manifest_path}"))
        }
    }
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .with_context(|| format!("decoding effect manifest {manifest_path}"))?;
    let item = manifest.get("item").unwrap_or(&manifest);
    let data = decode_payload(hashed_blob(archive, item, "data", "effect")?)?;
    let data: Value = serde_json::from_slice(&data).context("decoding EffectData JSON")?;
    let clips = data
        .get("clips")
        .and_then(Value::as_array)
        .context("EffectData has no clips array")?;
    let audio = optional_hashed_blob(archive, item, "audio", "effect")?;
    let mut audio_archive = audio
        .map(|bytes| ZipArchive::new(Cursor::new(bytes)).context("effect audio is not a ZIP"))
        .transpose()?;
    if let Some(nested) = audio_archive.as_ref() {
        check_archive_count(nested, "effect audio archive")?;
    }
    let mut result = std::collections::BTreeMap::new();
    for (index, clip) in clips.iter().enumerate() {
        let clip_name = clip
            .get("name")
            .and_then(Value::as_str)
            .with_context(|| format!("EffectData clip {index} has no name"))?;
        let filename = clip
            .get("filename")
            .and_then(Value::as_str)
            .with_context(|| format!("EffectData clip {clip_name:?} has no filename"))?;
        let bytes = match audio_archive.as_mut() {
            Some(nested) => match nested.by_name(filename) {
                Ok(mut entry) => {
                    let mut bytes = Vec::new();
                    entry
                        .by_ref()
                        .take((MAX_MEMBER_BYTES as u64) + 1)
                        .read_to_end(&mut bytes)
                        .with_context(|| format!("reading effect audio clip {filename:?}"))?;
                    ensure!(
                        bytes.len() <= MAX_MEMBER_BYTES,
                        "effect audio clip {filename:?} exceeds the input limit"
                    );
                    Some(bytes)
                }
                Err(zip::result::ZipError::FileNotFound) => None,
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("reading effect audio clip {filename:?}"))
                }
            },
            None => None,
        };
        ensure!(
            result.insert(clip_name.to_owned(), bytes).is_none(),
            "EffectData contains duplicate clip name {clip_name:?}"
        );
    }
    Ok(Some(formats::EffectAssets { clips: result }))
}

fn optional_hashed_blob<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    item: &Value,
    role: &str,
    kind: &str,
) -> Result<Option<Vec<u8>>> {
    let Some(resource) = item.get(role) else {
        return Ok(None);
    };
    let hash = resource
        .get("hash")
        .and_then(Value::as_str)
        .with_context(|| format!("{kind} manifest has invalid {role} reference"))?;
    ensure!(
        hash.len() == 40 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "{kind} {role} hash is not a SHA-1 digest"
    );
    let path = format!("sonolus/repository/{hash}");
    let mut payload = Vec::new();
    match archive.by_name(&path) {
        Ok(mut entry) => {
            entry
                .by_ref()
                .take((MAX_MEMBER_BYTES as u64) + 1)
                .read_to_end(&mut payload)
                .with_context(|| format!("reading {kind} {role} payload {path}"))?;
        }
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("reading {kind} {role} payload {path}"))
        }
    }
    ensure!(
        payload.len() <= MAX_MEMBER_BYTES,
        "{kind} {role} payload exceeds the input limit"
    );
    let actual = hex::encode(Sha1::digest(&payload));
    ensure!(
        actual == hash,
        "{kind} {role} payload digest does not match its manifest"
    );
    Ok(Some(payload))
}

fn json_u32(value: &Value, key: &str, label: &str) -> Result<u32> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|number| u32::try_from(number).ok())
        .with_context(|| format!("{label} has invalid {key}"))
}

#[cfg(test)]
mod package_compatibility_tests {
    use super::*;
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn engine() -> EnginePackage {
        EnginePackage {
            root: std::path::PathBuf::new(),
            metadata: serde_json::from_value(serde_json::json!({
                "skin_name": "engine-default"
            }))
            .unwrap(),
            configuration: serde_json::json!({}),
            rom: Vec::new(),
            play: None,
            watch: serde_json::from_value(serde_json::json!({ "nodes": [] })).unwrap(),
        }
    }

    fn engine_archive() -> Vec<u8> {
        engine_archive_with_rom(b"rom-payload")
    }

    fn engine_archive_with_rom(rom_payload: &[u8]) -> Vec<u8> {
        engine_archive_with_members(&[
            (
                "ENGINE.JSON",
                br#"{"skin_name":"engine-default"}"#.as_slice(),
            ),
            ("engineconfiguration", br#"{}"#.as_slice()),
            ("ENGINEWATCHDATA", br#"{"nodes":[]}"#.as_slice()),
            ("nested/ROM", rom_payload),
        ])
    }

    fn engine_archive_with_members(members: &[(&str, &[u8])]) -> Vec<u8> {
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in members {
            archive
                .start_file(name, SimpleFileOptions::default())
                .unwrap();
            archive.write_all(bytes).unwrap();
        }
        archive.finish().unwrap().into_inner()
    }

    fn resource_archive_with_skin(name: &str) -> Vec<u8> {
        let skin_data = br#"{"width":1,"height":1,"interpolation":false,"sprites":[]}"#.to_vec();
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            1,
            1,
            image::Rgba([255, 255, 255, 255]),
        ))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
        let texture = png.into_inner();
        let data_hash = hex::encode(Sha1::digest(&skin_data));
        let texture_hash = hex::encode(Sha1::digest(&texture));
        let manifest = serde_json::to_vec(&serde_json::json!({
            "item": {
                "data": { "hash": data_hash.clone() },
                "texture": { "hash": texture_hash.clone() }
            }
        }))
        .unwrap();

        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        for (path, bytes) in [
            (format!("sonolus/skins/{name}"), manifest),
            (format!("sonolus/repository/{data_hash}"), skin_data),
            (format!("sonolus/repository/{texture_hash}"), texture),
        ] {
            archive
                .start_file(path, SimpleFileOptions::default())
                .unwrap();
            archive.write_all(&bytes).unwrap();
        }
        archive.finish().unwrap().into_inner()
    }

    #[test]
    fn engine_loader_accepts_case_and_path_variants_for_members() {
        let engine = load_engine(&engine_archive()).unwrap();
        assert_eq!(engine.rom, b"rom-payload");
    }

    #[test]
    fn engine_loader_rejects_duplicate_case_insensitive_member_basenames() {
        let archive = engine_archive_with_members(&[
            (
                "ENGINE.JSON",
                br#"{"skin_name":"engine-default"}"#.as_slice(),
            ),
            ("engineconfiguration", br#"{}"#.as_slice()),
            ("ENGINEWATCHDATA", br#"{"nodes":[]}"#.as_slice()),
            ("ROM", b"first"),
            ("nested/rom", b"second"),
        ]);

        let error = load_engine(&archive).unwrap_err().to_string();
        assert!(error.contains("ambiguous"), "{error}");
        assert!(error.contains("ROM"), "{error}");
        assert!(error.contains("nested/rom"), "{error}");
    }

    #[test]
    fn engine_loader_decompresses_gzip_rom_binary_payloads() {
        use flate2::{write::GzEncoder, Compression};

        let values = [
            f32::from_bits(0x3f80_0001),
            f32::INFINITY,
            f32::NEG_INFINITY,
        ];
        let expected = values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>();
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&expected).unwrap();
        let compressed_rom = encoder.finish().unwrap();

        let engine = load_engine(&engine_archive_with_rom(&compressed_rom)).unwrap();
        assert_eq!(engine.rom, expected);
        let decoded = engine
            .rom
            .chunks_exact(4)
            .map(|bytes| f32::from_le_bytes(bytes.try_into().unwrap()))
            .collect::<Vec<_>>();
        assert_eq!(decoded[0], values[0]);
        assert!(decoded[1].is_infinite() && decoded[1].is_sign_positive());
        assert!(decoded[2].is_infinite() && decoded[2].is_sign_negative());
    }

    #[test]
    fn resources_use_explicit_skin_override_during_loading() {
        let engine = engine();
        let archive = resource_archive_with_skin("chosen-skin");
        let assets = load_resources(&engine, &archive, Some("chosen-skin")).unwrap();
        assert_eq!((assets.skin.width, assets.skin.height), (1, 1));
        assert!(load_resources(&engine, &archive, None).is_err());
    }

    #[test]
    fn explicit_skin_selection_overrides_engine_default() {
        let engine = engine();
        assert_eq!(
            selected_skin_name(&engine, Some("coconut-next-sekai-1")).unwrap(),
            "coconut-next-sekai-1"
        );
    }

    #[test]
    fn blank_skin_selection_keeps_engine_default() {
        let engine = engine();
        assert_eq!(
            selected_skin_name(&engine, Some("")).unwrap(),
            "engine-default"
        );
    }

    #[test]
    fn pinned_nse_engine_and_skin_load_through_browser_core() {
        use std::{fs, path::PathBuf, sync::Arc};

        let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let engine_bytes = fs::read(repository.join("assets/nse/next-sekai-engine.zip")).unwrap();
        let official_engine = load_engine(&engine_bytes).unwrap();
        assert_eq!(official_engine.metadata.version, Some(13));
        assert!(official_engine.metadata.is_next_sekai());
        assert_eq!(
            selected_skin_name(&official_engine, None).unwrap(),
            formats::NEXT_SEKAI_SKIN_NAME
        );

        let skin_bytes = fs::read(repository.join("web/static/nse/next-sekai-skin.scp")).unwrap();
        let skin = load_skin_archive(&skin_bytes, formats::NEXT_SEKAI_SKIN_NAME).unwrap();
        assert!(!skin.sprites.is_empty());
        let cached_skin = load_skin_archive(&skin_bytes, formats::NEXT_SEKAI_SKIN_NAME).unwrap();
        assert!(Arc::ptr_eq(&skin, &cached_skin));

        let mut nse_without_other_resource_defaults = engine();
        nse_without_other_resource_defaults.metadata.version = Some(13);
        nse_without_other_resource_defaults.metadata.title =
            Some(serde_json::json!({"en":"Next SEKAI"}));
        nse_without_other_resource_defaults.metadata.skin_name =
            Some(formats::NEXT_SEKAI_SKIN_NAME.to_owned());
        let empty_resources = ZipWriter::new(Cursor::new(Vec::new()))
            .finish()
            .unwrap()
            .into_inner();
        let loaded = load_resources_with_nse_skin(
            &nse_without_other_resource_defaults,
            &empty_resources,
            None,
            Some(&skin),
        )
        .unwrap();
        assert_eq!(loaded.skin.sprites.len(), skin.sprites.len());
        assert_eq!(loaded.skin.rgba, skin.rgba);
    }

    /// Engine whose metadata declares the given resource defaults (any
    /// category may be omitted to mean "the engine declares none").
    fn engine_with_defaults(
        skin: Option<&str>,
        background: Option<&str>,
        effect: Option<&str>,
        particle: Option<&str>,
    ) -> EnginePackage {
        let mut value = serde_json::json!({});
        for (key, name) in [
            ("skin_name", skin),
            ("background_name", background),
            ("effect_name", effect),
            ("particle_name", particle),
        ] {
            if let Some(name) = name {
                value[key] = serde_json::json!(name);
            }
        }
        let mut engine = engine();
        engine.metadata = serde_json::from_value(value).unwrap();
        engine
    }

    /// Archive holding only the named skin plus an empty effect named `effect`.
    fn archive_with_skin_and_effect(skin: &str, effect: &str) -> Vec<u8> {
        let skin_archive = resource_archive_with_skin(skin);
        let effect_data = br#"{"clips":[]}"#.to_vec();
        let effect_hash = hex::encode(Sha1::digest(&effect_data));
        let manifest = serde_json::to_vec(&serde_json::json!({
            "item": { "data": { "hash": effect_hash.clone() } }
        }))
        .unwrap();
        let mut archive = ZipArchive::new(Cursor::new(skin_archive)).unwrap();
        let mut out = ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).unwrap();
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).unwrap();
            out.start_file(entry.name().to_owned(), SimpleFileOptions::default())
                .unwrap();
            out.write_all(&bytes).unwrap();
        }
        out.start_file(
            format!("sonolus/effects/{effect}"),
            SimpleFileOptions::default(),
        )
        .unwrap();
        out.write_all(&manifest).unwrap();
        out.start_file(
            format!("sonolus/repository/{effect_hash}"),
            SimpleFileOptions::default(),
        )
        .unwrap();
        out.write_all(&effect_data).unwrap();
        out.finish().unwrap().into_inner()
    }

    #[test]
    fn bundled_wire_value_maps_to_the_bundled_choice() {
        assert_eq!(
            ResourceChoice::from_wire(BUNDLED_CHOICE),
            ResourceChoice::Bundled
        );
        assert_ne!(BUNDLED_CHOICE, NONE_CHOICE);
    }

    #[test]
    fn bundled_choice_without_loaded_defaults_is_an_error() {
        let engine = engine_with_defaults(None, Some("coconut-next-sekai-1"), None, None);
        let archive = resource_archive_with_skin("custom-skin");
        let error = load_resources_selected(
            &engine,
            &archive,
            ResourceSelection::from_wire("custom-skin", BUNDLED_CHOICE, "none", "none"),
            None,
        )
        .err()
        .expect("the bundled choice must fail without loaded defaults");
        assert!(
            format!("{error:#}").contains("Next SEKAI defaults archive is not loaded"),
            "unexpected error: {error:#}"
        );
    }

    #[test]
    fn bundled_defaults_must_be_a_zip_archive() {
        assert!(validate_bundled_defaults(b"not a zip").is_err());
    }

    #[test]
    fn wire_values_map_to_choices() {
        assert_eq!(ResourceChoice::from_wire(""), ResourceChoice::EngineDefault);
        assert_eq!(ResourceChoice::from_wire("none"), ResourceChoice::Nothing);
        assert_eq!(
            ResourceChoice::from_wire("custom-skin"),
            ResourceChoice::Named("custom-skin")
        );
    }

    #[test]
    fn custom_archive_with_names_unlike_engine_defaults_loads_when_optional_categories_are_none() {
        // The engine declares defaults that the archive does not contain.
        let engine = engine_with_defaults(
            Some("coconut-next-sekai-1"),
            Some("coconut-next-sekai-1"),
            Some("coconut-next-sekai-1"),
            Some("coconut-next-sekai-1"),
        );
        let archive = resource_archive_with_skin("custom-skin");
        let assets = load_resources_selected(
            &engine,
            &archive,
            ResourceSelection::from_wire("custom-skin", "none", "none", "none"),
            None,
        )
        .unwrap();
        assert_eq!((assets.skin.width, assets.skin.height), (1, 1));
        assert!(assets.background.is_none());
        assert!(assets.effects.is_none());
        assert!(assets.particles.is_none());
    }

    #[test]
    fn named_background_missing_from_archive_is_an_error_naming_it() {
        let engine = engine_with_defaults(None, None, None, None);
        let archive = resource_archive_with_skin("custom-skin");
        let error = load_resources_selected(
            &engine,
            &archive,
            ResourceSelection::from_wire("custom-skin", "missing-bg", "none", "none"),
            None,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(error.contains("missing-bg"), "{error}");
        assert!(error.contains("missing from SCP"), "{error}");
    }

    #[test]
    fn skin_cannot_be_none() {
        let engine = engine_with_defaults(Some("engine-default"), None, None, None);
        let archive = resource_archive_with_skin("custom-skin");
        let error = load_resources_selected(
            &engine,
            &archive,
            ResourceSelection::from_wire("none", "none", "none", "none"),
            None,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(error.contains("skin resource is required"), "{error}");
    }

    #[test]
    fn explicit_custom_skin_bypasses_bundled_next_sekai_skin() {
        let mut engine =
            engine_with_defaults(Some(formats::NEXT_SEKAI_SKIN_NAME), None, None, None);
        engine.metadata.version = Some(13);
        engine.metadata.title = Some(serde_json::json!({"en": "Next SEKAI"}));
        let bundled = load_skin_archive(
            &resource_archive_with_skin(formats::NEXT_SEKAI_SKIN_NAME),
            formats::NEXT_SEKAI_SKIN_NAME,
        )
        .unwrap();
        let empty = ZipWriter::new(Cursor::new(Vec::new()))
            .finish()
            .unwrap()
            .into_inner();

        let with_default = load_resources_selected(
            &engine,
            &empty,
            ResourceSelection::default(),
            Some(&bundled),
        )
        .unwrap();
        assert!(Arc::ptr_eq(&with_default.skin, &bundled));

        let custom = resource_archive_with_skin("custom-skin");
        let explicit = load_resources_selected(
            &engine,
            &custom,
            ResourceSelection::from_wire("custom-skin", "none", "none", "none"),
            Some(&bundled),
        )
        .unwrap();
        assert!(!Arc::ptr_eq(&explicit.skin, &bundled));
    }

    #[test]
    fn named_effect_uses_archive_and_missing_named_effect_is_an_error() {
        let engine = engine_with_defaults(None, None, Some("coconut-next-sekai-1"), None);
        let archive = archive_with_skin_and_effect("custom-skin", "custom-fx");
        let loaded = load_resources_selected(
            &engine,
            &archive,
            ResourceSelection::from_wire("custom-skin", "none", "custom-fx", "none"),
            None,
        )
        .unwrap();
        assert!(loaded.effects.is_some());

        let error = load_resources_selected(
            &engine,
            &archive,
            ResourceSelection::from_wire("custom-skin", "none", "absent-fx", "none"),
            None,
        )
        .err()
        .unwrap()
        .to_string();
        assert!(error.contains("absent-fx"), "{error}");
    }

    fn bundled_names(effect: &str) -> Vec<(String, String)> {
        vec![("effects".to_owned(), effect.to_owned())]
    }

    #[test]
    fn bundled_choice_takes_its_name_from_the_bundled_engine_not_the_selected_engine() {
        // The selected engine declares "wrong-fx", which the bundled defaults do not contain.
        let engine = engine_with_defaults(None, None, Some("wrong-fx"), None);
        let defaults = archive_with_skin_and_effect("bundled-skin", "bundled-fx");
        let names = bundled_names("bundled-fx");
        let archive = resource_archive_with_skin("custom-skin");
        let loaded = load_resources_selected_with_defaults(
            &engine,
            &archive,
            ResourceSelection::from_wire("custom-skin", "none", BUNDLED_CHOICE, "none"),
            None,
            Some(BundledDefaults { archive: &defaults, engine_names: &names }),
        )
        .unwrap();
        assert!(loaded.effects.is_some());
    }

    #[test]
    fn bundled_choice_uses_the_only_item_when_the_bundled_engine_name_is_absent() {
        let engine = engine_with_defaults(None, None, Some("wrong-fx"), None);
        let defaults = archive_with_skin_and_effect("bundled-skin", "only-fx");
        let archive = resource_archive_with_skin("custom-skin");
        let loaded = load_resources_selected_with_defaults(
            &engine,
            &archive,
            ResourceSelection::from_wire("custom-skin", "none", BUNDLED_CHOICE, "none"),
            None,
            Some(BundledDefaults { archive: &defaults, engine_names: &[] }),
        )
        .unwrap();
        assert!(loaded.effects.is_some());
    }

    #[test]
    fn bundled_choice_with_no_matching_or_single_item_is_an_error_not_none() {
        let engine = engine_with_defaults(None, None, None, None);
        // The bundled archive has no effects at all, and the bundled engine's name is missing from it.
        let defaults = resource_archive_with_skin("bundled-skin");
        let archive = resource_archive_with_skin("custom-skin");
        let error = load_resources_selected_with_defaults(
            &engine,
            &archive,
            ResourceSelection::from_wire("custom-skin", "none", BUNDLED_CHOICE, "none"),
            None,
            Some(BundledDefaults { archive: &defaults, engine_names: &bundled_names("fx-missing") }),
        )
        .err()
        .expect("a missing bundled name must be an error");
        let text = format!("{error:#}");
        assert!(text.contains("fx-missing"), "{text}");
    }

    #[test]
    fn bundled_choice_without_loaded_defaults_names_the_missing_archive_for_every_category() {
        let engine = engine_with_defaults(None, None, None, None);
        let archive = resource_archive_with_skin("custom-skin");
        for selection in [
            ResourceSelection::from_wire("custom-skin", BUNDLED_CHOICE, "none", "none"),
            ResourceSelection::from_wire("custom-skin", "none", BUNDLED_CHOICE, "none"),
            ResourceSelection::from_wire("custom-skin", "none", "none", BUNDLED_CHOICE),
        ] {
            let error = load_resources_selected(&engine, &archive, selection, None).err().expect("must fail");
            assert!(format!("{error:#}").contains("Next SEKAI defaults archive is not loaded"), "{error:#}");
        }
    }

    #[test]
    fn bundled_skin_choice_uses_the_bundled_skin_with_a_custom_engine() {
        let engine = engine_with_defaults(Some("engine-skin"), None, None, None);
        let bundled = load_skin_archive(
            &resource_archive_with_skin(formats::NEXT_SEKAI_SKIN_NAME),
            formats::NEXT_SEKAI_SKIN_NAME,
        )
        .unwrap();
        let archive = resource_archive_with_skin("custom-skin");
        let loaded = load_resources_selected(
            &engine,
            &archive,
            ResourceSelection::from_wire(BUNDLED_CHOICE, "none", "none", "none"),
            Some(&bundled),
        )
        .unwrap();
        assert!(Arc::ptr_eq(&loaded.skin, &bundled));
    }

    #[test]
    fn bundled_skin_choice_without_a_loaded_bundled_skin_is_an_error() {
        let engine = engine_with_defaults(None, None, None, None);
        let archive = resource_archive_with_skin("custom-skin");
        let error = load_resources_selected(
            &engine,
            &archive,
            ResourceSelection::from_wire(BUNDLED_CHOICE, "none", "none", "none"),
            None,
        )
        .err()
        .expect("must fail");
        assert!(format!("{error:#}").contains("Next SEKAI skin was not loaded"), "{error:#}");
    }
}
