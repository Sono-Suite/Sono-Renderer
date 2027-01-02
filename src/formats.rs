use anyhow::{anyhow, bail, Context, Result};
use flate2::read::{GzDecoder, ZlibDecoder};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::{
    collections::{BTreeSet, HashMap},
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::SystemTime,
};
use zip::ZipArchive;

pub const NEXT_SEKAI_SKIN_NAME: &str = "coconut-next-sekai-1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineMetadata {
    #[serde(default)]
    pub version: Option<u64>,
    #[serde(default)]
    pub title: Option<Value>,
    #[serde(default)]
    pub skin_name: Option<String>,
    #[serde(default)]
    pub background_name: Option<String>,
    #[serde(default)]
    pub effect_name: Option<String>,
    #[serde(default)]
    pub particle_name: Option<String>,
    #[serde(default)]
    pub skin: Option<Value>,
    #[serde(default)]
    pub background: Option<Value>,
    #[serde(default)]
    pub effect: Option<Value>,
    #[serde(default)]
    pub particle: Option<Value>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}
impl EngineMetadata {
    /// Identify NSE packages from their Sonolus engine format metadata. The
    /// official npm package uses the stable `next-sekai` name and upstream
    /// repository URL; server-exported EngineItems may use `Next SEKAI` titles.
    pub fn is_next_sekai(&self) -> bool {
        if self.version != Some(13) {
            return false;
        }
        fn has_identity(value: &Value) -> bool {
            match value {
                Value::String(value) => {
                    let normalized = value.to_ascii_lowercase().replace('-', " ");
                    normalized.contains("next sekai")
                }
                Value::Array(values) => values.iter().any(has_identity),
                Value::Object(values) => values.values().any(has_identity),
                _ => false,
            }
        }
        self.title.as_ref().is_some_and(has_identity) || self.extra.values().any(has_identity)
    }

    pub fn resource_defaults(&self) -> Vec<(String, String)> {
        let pairs = [
            ("skins", self.skin_name.as_ref(), self.skin.as_ref()),
            (
                "backgrounds",
                self.background_name.as_ref(),
                self.background.as_ref(),
            ),
            ("effects", self.effect_name.as_ref(), self.effect.as_ref()),
            (
                "particles",
                self.particle_name.as_ref(),
                self.particle.as_ref(),
            ),
        ];
        pairs
            .into_iter()
            .filter_map(|(category, legacy, item)| {
                legacy
                    .cloned()
                    .or_else(|| {
                        item.and_then(|v| v.get("name").and_then(Value::as_str).map(str::to_owned))
                            .or_else(|| item.and_then(Value::as_str).map(str::to_owned))
                    })
                    .map(|name| (category.to_owned(), name))
            })
            .collect()
    }
}

/// Locate the active NxSk archive beside the selected engine, in the verified
/// user-local NSE update cache, or alongside the installed application.
/// External engine paths do not change the app bundle.
pub fn bundled_next_sekai_skin_path(engine_path: &Path) -> Option<PathBuf> {
    if let Some(candidate) = engine_path
        .parent()
        .map(|parent| parent.join("next-sekai-skin.scp"))
        .filter(|path| path.is_file())
    {
        return Some(candidate);
    }
    if let Some(active) = crate::nse_updater::resolve_active_nse_skin_path() {
        return Some(active);
    }
    let executable = std::env::current_exe().ok()?;
    executable
        .parent()?
        .ancestors()
        .map(|directory| directory.join("assets/nse/next-sekai-skin.scp"))
        .find(|path| path.is_file())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LevelData {
    #[serde(default, rename = "bgmOffset", alias = "bgm_offset")]
    pub bgm_offset: Option<f64>,
    #[serde(default)]
    pub entities: Vec<LevelEntity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LevelEntity {
    #[serde(default)]
    pub archetype: Value,
    #[serde(default)]
    pub data: Value,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnginePackage {
    pub root: PathBuf,
    pub metadata: EngineMetadata,
    pub configuration: Value,
    pub rom: Vec<u8>,
    /// Level-facing archetype declarations. Older/synthetic packages may omit
    /// this member; callers must then keep raw archetype editing available.
    #[serde(default)]
    pub play: Option<EnginePlayData>,
    pub watch: crate::watch::WatchData,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EnginePlayData {
    pub archetypes: Vec<EnginePlayArchetype>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct EnginePlayArchetype {
    pub name: String,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl EnginePackage {
    /// Names declared for LevelData entities by EnginePlayData. Watch
    /// archetypes describe runtime callbacks and are intentionally not used
    /// as a substitute when this declaration is absent.
    pub fn level_archetype_names(&self) -> Vec<&str> {
        self.play
            .as_ref()
            .map(|play| {
                play.archetypes
                    .iter()
                    .map(|archetype| archetype.name.as_str())
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScpIndex {
    pub resources: Vec<ScpResource>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScpResource {
    pub category: String,
    pub name: String,
    pub version: Option<u64>,
    pub files: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SkinSpriteAsset {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    /// Output vertex x/y expressions, with inputs ordered x1,y1,...,x4,y4.
    pub transform: [[f64; 8]; 8],
}

#[derive(Debug, Clone)]
pub struct SkinAssets {
    pub width: u32,
    pub height: u32,
    pub interpolation: bool,
    /// Decoded top-to-bottom RGBA8 atlas pixels.
    pub rgba: Vec<u8>,
    pub sprites: std::collections::BTreeMap<String, SkinSpriteAsset>,
}

#[derive(Debug, Clone)]
pub struct EffectAssets {
    /// Decoded clip files keyed by the `name` in EffectData. `None` means the
    /// EffectData entry was valid but its optional audio member was unavailable.
    pub clips: std::collections::BTreeMap<String, Option<Vec<u8>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParticleAssets {
    pub width: u32,
    pub height: u32,
    pub interpolation: bool,
    pub rgba: Vec<u8>,
    pub sprites: Vec<ParticleSpriteAsset>,
    pub effects: std::collections::BTreeMap<String, ParticleEffectData>,
    /// Effect-local failures skipped by the permissive renderer loader.
    #[serde(default)]
    pub warnings: Vec<ParticleResourceWarning>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParticleResourceWarning {
    pub resource_name: String,
    pub effect_name: String,
    pub reason: String,
}

impl std::fmt::Display for ParticleResourceWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "particle resource {:?}: skipped effect {:?}: {}",
            self.resource_name, self.effect_name, self.reason
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleValidationMode {
    /// Skip effect-local invalid entries and retain the rest of the resource.
    Permissive,
    /// Reject the resource at its first invalid effect for diagnostics.
    Strict,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParticleSpriteAsset {
    pub x: u32,
    pub y: u32,
    #[serde(rename = "w")]
    pub width: u32,
    #[serde(rename = "h")]
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParticleEffectData {
    pub name: String,
    pub transform: std::collections::BTreeMap<String, std::collections::BTreeMap<String, f64>>,
    pub groups: Vec<ParticleGroupData>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParticleGroupData {
    pub count: u32,
    pub particles: Vec<ParticleDataEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParticleDataEntry {
    pub sprite: usize,
    pub color: String,
    pub start: f64,
    pub duration: f64,
    pub x: ParticleProperty,
    pub y: ParticleProperty,
    pub w: ParticleProperty,
    pub h: ParticleProperty,
    pub r: ParticleProperty,
    pub a: ParticleProperty,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParticleProperty {
    #[serde(default)]
    pub from: std::collections::BTreeMap<String, f64>,
    #[serde(default)]
    pub to: std::collections::BTreeMap<String, f64>,
    #[serde(default)]
    pub ease: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundData {
    #[serde(default, rename = "aspectRatio")]
    pub aspect_ratio: Option<f64>,
    pub fit: String,
    pub color: String,
    #[serde(default, rename = "scaleX")]
    pub scale_x: Option<f64>,
    #[serde(default, rename = "scaleY")]
    pub scale_y: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundConfiguration {
    #[serde(default)]
    pub blur: f64,
    #[serde(default = "default_background_mask")]
    pub mask: String,
}

fn default_background_mask() -> String {
    "#0000".to_owned()
}

#[derive(Debug, Clone)]
pub struct BackgroundAssets {
    pub width: u32,
    pub height: u32,
    /// Top-to-bottom RGBA8 background image.
    pub rgba: Vec<u8>,
    pub data: BackgroundData,
    pub configuration: BackgroundConfiguration,
}

impl BackgroundData {
    /// Resolve the initial Runtime Background quad in Sonolus screen coordinates.
    pub fn runtime_quad(
        &self,
        screen_aspect_ratio: f64,
        natural_image_aspect_ratio: f64,
    ) -> Result<[[f64; 2]; 4]> {
        if !screen_aspect_ratio.is_finite() || screen_aspect_ratio <= 0.0 {
            bail!("screen aspect ratio must be finite and positive");
        }
        let image_aspect_ratio = self.aspect_ratio.unwrap_or(natural_image_aspect_ratio);
        if !image_aspect_ratio.is_finite() || image_aspect_ratio <= 0.0 {
            bail!("background aspect ratio must be finite and positive");
        }
        let (mut half_width, mut half_height) = match self.fit.as_str() {
            "width" => (
                screen_aspect_ratio,
                screen_aspect_ratio / image_aspect_ratio,
            ),
            "height" => (image_aspect_ratio, 1.0),
            "contain" if image_aspect_ratio >= screen_aspect_ratio => (
                screen_aspect_ratio,
                screen_aspect_ratio / image_aspect_ratio,
            ),
            "contain" => (image_aspect_ratio, 1.0),
            "cover" if image_aspect_ratio >= screen_aspect_ratio => (image_aspect_ratio, 1.0),
            "cover" => (
                screen_aspect_ratio,
                screen_aspect_ratio / image_aspect_ratio,
            ),
            fit => bail!("unsupported background fit mode {fit:?}"),
        };
        let scale_x = self.scale_x.unwrap_or(1.0);
        let scale_y = self.scale_y.unwrap_or(1.0);
        if !scale_x.is_finite() || !scale_y.is_finite() {
            bail!("background scales must be finite");
        }
        half_width *= scale_x;
        half_height *= scale_y;
        Ok([
            [-half_width, -half_height],
            [-half_width, half_height],
            [half_width, half_height],
            [half_width, -half_height],
        ])
    }
}

fn read_payload(path: &Path) -> Result<Vec<u8>> {
    let data = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    decode_payload(data)
}
fn decode_payload(data: Vec<u8>) -> Result<Vec<u8>> {
    if data.starts_with(&[0x1f, 0x8b]) {
        let mut decoder = GzDecoder::new(data.as_slice());
        let mut decoded = Vec::new();
        decoder.read_to_end(&mut decoded)?;
        Ok(decoded)
    } else {
        Ok(data)
    }
}
fn zip_member(path: &Path, candidates: &[&str]) -> Result<Vec<u8>> {
    zip_member_optional(path, candidates)?
        .ok_or_else(|| anyhow!("none of {:?} found in {}", candidates, path.display()))
}
fn zip_member_optional(path: &Path, candidates: &[&str]) -> Result<Option<Vec<u8>>> {
    let file =
        fs::File::open(path).with_context(|| format!("opening package {}", path.display()))?;
    let mut zip = ZipArchive::new(file).context("package is not a valid ZIP archive")?;
    let Some(index) =
        crate::zip_member::select_index(&mut zip, candidates, "engine package member")?
    else {
        return Ok(None);
    };
    let mut entry = zip.by_index(index)?;
    let mut data = Vec::new();
    entry.read_to_end(&mut data)?;
    decode_payload(data).map(Some)
}

fn json_file(path: &Path) -> Result<Value> {
    serde_json::from_slice(&read_payload(path)?)
        .with_context(|| format!("decoding JSON {}", path.display()))
}
fn pick_optional(root: &Path, candidates: &[&str]) -> Result<Option<PathBuf>> {
    let entries = fs::read_dir(root)
        .with_context(|| format!("reading engine directory {}", root.display()))?
        .map(|entry| {
            let entry = entry?;
            Ok((
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            ))
        })
        .collect::<std::io::Result<Vec<_>>>()?;
    for name in candidates {
        if let Some((_, path)) = entries
            .iter()
            .find(|(entry_name, path)| entry_name == name && path.is_file())
        {
            return Ok(Some(path.clone()));
        }
        let mut matches = entries
            .iter()
            .filter(|(entry_name, path)| path.is_file() && entry_name.eq_ignore_ascii_case(name))
            .map(|(_, path)| path.clone());
        if let Some(path) = matches.next() {
            if matches.next().is_some() {
                bail!(
                    "multiple case-insensitive matches for {name:?} under {}",
                    root.display()
                );
            }
            return Ok(Some(path));
        }
    }
    Ok(None)
}
fn pick(root: &Path, candidates: &[&str]) -> Result<PathBuf> {
    pick_optional(root, candidates)?
        .ok_or_else(|| anyhow!("none of {:?} found under {}", candidates, root.display()))
}

pub fn load_engine(path: &Path) -> Result<EnginePackage> {
    if path.is_file() && is_zip_archive(path)? {
        let metadata: EngineMetadata =
            serde_json::from_slice(&zip_member(path, &["engine.json", "item.json"])?)?;
        let configuration = serde_json::from_slice(&zip_member(
            path,
            &["EngineConfiguration", "configuration"],
        )?)?;
        // Engine Rom is optional in EngineItem. An absent ROM is an empty ROM
        // block; Watch reads from its unpopulated slots resolve to zero.
        let rom = zip_member_optional(path, &["EngineRom", "rom"])?.unwrap_or_default();
        let play = zip_member_optional(path, &["EnginePlayData", "playData", "play_data"])?
            .map(|bytes| {
                serde_json::from_slice(&bytes)
                    .context("decoding EnginePlayData level archetype declarations")
            })
            .transpose()?;
        let watch = serde_json::from_slice(&zip_member(
            path,
            &["EngineWatchData", "watchData", "watch_data"],
        )?)?;
        return Ok(EnginePackage {
            root: path.to_path_buf(),
            metadata,
            configuration,
            rom,
            play,
            watch: serde_json::from_value(watch)?,
        });
    }
    let root = if path.is_file() {
        path.parent().unwrap_or(Path::new(".")).to_path_buf()
    } else {
        path.to_path_buf()
    };
    let meta_path = pick(&root, &["engine.json", "item.json"])?;
    let metadata: EngineMetadata = serde_json::from_value(json_file(&meta_path)?)?;
    let config = pick(&root, &["EngineConfiguration", "configuration"])?;
    let rom = pick_optional(&root, &["EngineRom", "rom"])?;
    let play_path = pick_optional(&root, &["EnginePlayData", "playData", "play_data"])?;
    let play = play_path
        .map(|path| {
            serde_json::from_slice(&read_payload(&path)?)
                .with_context(|| format!("decoding EnginePlayData {}", path.display()))
        })
        .transpose()?;
    let watch = pick(&root, &["EngineWatchData", "watchData", "watch_data"])?;
    let watch_value = json_file(&watch)?;
    Ok(EnginePackage {
        root,
        metadata,
        configuration: json_file(&config)?,
        rom: rom
            .map(|path| read_payload(&path))
            .transpose()?
            .unwrap_or_default(),
        play,
        watch: serde_json::from_value(watch_value)?,
    })
}

fn is_zip_archive(path: &Path) -> Result<bool> {
    let file =
        fs::File::open(path).with_context(|| format!("opening engine {}", path.display()))?;
    match ZipArchive::new(file) {
        Ok(_) => Ok(true),
        Err(error)
            if path.extension().is_some_and(|extension| {
                extension.to_string_lossy().eq_ignore_ascii_case("zip")
            }) =>
        {
            Err(error).context("engine archive is not a valid ZIP file")
        }
        Err(_) => Ok(false),
    }
}

/// ZIP packages are recognised by their first bytes, not by file name: some
/// tools save gzip or plain JSON `LevelData` as `.zip`.
fn is_zip_file(path: &Path) -> bool {
    let mut magic = [0; 4];
    fs::File::open(path).is_ok_and(|mut file| {
        file.read_exact(&mut magic).is_ok() && matches!(&magic, b"PK\x03\x04" | b"PK\x05\x06")
    })
}

pub fn load_level(path: &Path) -> Result<LevelData> {
    if path.is_file() && is_zip_file(path) {
        let mut level: LevelData =
            serde_json::from_slice(&zip_member(path, &["level.data", "data", "LevelData"])?)?;
        level.metadata = match zip_member(path, &["item.json"]) {
            Ok(bytes) => Some(serde_json::from_slice(&bytes)?),
            Err(_) => None,
        };
        return Ok(level);
    }
    if path.is_dir() {
        let data = pick(path, &["level.data", "data", "LevelData"])?;
        let mut level = load_level_data(&data)?;
        let metadata = path.join("item.json");
        level.metadata = metadata
            .is_file()
            .then(|| json_file(&metadata))
            .transpose()?;
        return Ok(level);
    }
    // Standalone LevelData (including level.json.gz) has no metadata
    // dependency. An adjacent item.json belongs to the legacy package adapter.
    load_level_data(path)
}

/// Authoring/UI entry point with a bounded archive and decompression budget.
/// The ordinary renderer keeps its established loader and acceptance rules.
pub fn load_level_bounded(path: &Path, max_bytes: usize) -> Result<LevelData> {
    let metadata =
        fs::metadata(path).with_context(|| format!("accessing level {}", path.display()))?;
    if metadata.is_file() && metadata.len() > max_bytes as u64 {
        bail!("level input exceeds the authoring size limit of {max_bytes} bytes");
    }
    if path.is_file() && is_zip_file(path) {
        let mut level: LevelData = serde_json::from_slice(&zip_member_bounded(
            path,
            &["level.data", "data", "LevelData"],
            max_bytes,
        )?)?;
        level.metadata = match zip_member_bounded(path, &["item.json"], max_bytes) {
            Ok(bytes) => Some(serde_json::from_slice(&bytes)?),
            Err(_) => None,
        };
        return Ok(level);
    }
    if path.is_dir() {
        let data = pick(path, &["level.data", "data", "LevelData"])?;
        let mut level = load_level_data_bounded(&data, max_bytes)?;
        let metadata = path.join("item.json");
        level.metadata = metadata
            .is_file()
            .then(|| {
                read_payload_bounded(&metadata, max_bytes).and_then(|bytes| {
                    serde_json::from_slice(&bytes).context("decoding level item metadata")
                })
            })
            .transpose()?;
        return Ok(level);
    }
    load_level_data_bounded(path, max_bytes)
}

/// Load Sonolus LevelData directly from JSON or gzip-compressed JSON.
/// No level item metadata, archive, cover, or music file is required here.
pub fn load_level_data(path: &Path) -> Result<LevelData> {
    let level: LevelData = serde_json::from_slice(&read_payload(path)?)
        .with_context(|| format!("decoding level data {}", path.display()))?;
    Ok(level)
}

pub fn load_level_data_bounded(path: &Path, max_bytes: usize) -> Result<LevelData> {
    let data = read_payload_bounded(path, max_bytes)?;
    serde_json::from_slice(&data)
        .with_context(|| format!("decoding bounded LevelData {}", path.display()))
}

fn read_payload_bounded(path: &Path, max_bytes: usize) -> Result<Vec<u8>> {
    let metadata = fs::metadata(path).with_context(|| format!("accessing {}", path.display()))?;
    if !metadata.is_file() || metadata.len() > max_bytes as u64 {
        bail!(
            "input {} is not a regular file within the {max_bytes}-byte compressed size limit",
            path.display()
        );
    }
    decode_payload_bounded(fs::read(path)?, max_bytes)
}

fn decode_payload_bounded(data: Vec<u8>, max_bytes: usize) -> Result<Vec<u8>> {
    if data.starts_with(&[0x1f, 0x8b]) {
        let mut decoder =
            GzDecoder::new(data.as_slice()).take((max_bytes as u64).saturating_add(1));
        let mut decoded = Vec::new();
        decoder.read_to_end(&mut decoded)?;
        if decoded.len() > max_bytes {
            bail!("decompressed LevelData exceeds the {max_bytes}-byte authoring limit");
        }
        Ok(decoded)
    } else if data.len() > max_bytes {
        bail!("LevelData exceeds the {max_bytes}-byte authoring limit");
    } else {
        Ok(data)
    }
}

fn zip_member_bounded(path: &Path, candidates: &[&str], max_bytes: usize) -> Result<Vec<u8>> {
    let file =
        fs::File::open(path).with_context(|| format!("opening package {}", path.display()))?;
    let mut zip = ZipArchive::new(file).context("package is not a valid ZIP archive")?;
    if zip.len() > 100_000 {
        bail!("level archive has too many members for bounded authoring import");
    }
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let name = entry.name().to_owned();
        if candidates
            .iter()
            .any(|candidate| name == *candidate || name.ends_with(&format!("/{candidate}")))
        {
            let mut data = Vec::new();
            entry
                .by_ref()
                .take((max_bytes as u64).saturating_add(1))
                .read_to_end(&mut data)?;
            if data.len() > max_bytes {
                bail!("level archive member {name} exceeds the {max_bytes}-byte authoring limit");
            }
            return decode_payload_bounded(data, max_bytes);
        }
    }
    bail!("none of {candidates:?} found in {}", path.display())
}

pub fn inspect_scp(path: &Path) -> Result<ScpIndex> {
    let file = fs::File::open(path).with_context(|| format!("opening SCP {}", path.display()))?;
    let mut zip = ZipArchive::new(file).context("SCP is not a valid ZIP archive")?;
    let mut resources = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let n = entry.name().to_string();
        let parts: Vec<_> = n.split('/').collect();
        if parts.len() != 3
            || parts[0] != "sonolus"
            || parts[2].is_empty()
            || parts[2] == "list"
            || ![
                "skins",
                "backgrounds",
                "effects",
                "particles",
                "engines",
                "levels",
            ]
            .contains(&parts[1])
        {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let item = v.get("item").unwrap_or(&v);
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(parts[2])
            .to_string();
        let mut files = Vec::new();
        if let Some(obj) = item.as_object() {
            for (role, val) in obj {
                if let Some(hash) = val.get("hash").and_then(Value::as_str) {
                    files.push(format!("{role}:{hash}"));
                }
            }
        }
        resources.push(ScpResource {
            category: parts[1].to_string(),
            name,
            version: item.get("version").and_then(Value::as_u64),
            files,
        });
    }
    Ok(ScpIndex { resources })
}

/// Load the named skin's declared sprite names from an SCP content-addressed
/// repository. The referenced data payload's SHA-1 is verified before decode.
pub fn load_skin_sprite_names(path: &Path, name: &str) -> Result<BTreeSet<String>> {
    let file = fs::File::open(path).with_context(|| format!("opening SCP {}", path.display()))?;
    let mut zip = ZipArchive::new(file).context("SCP is not a valid ZIP archive")?;
    let manifest_path = format!("sonolus/skins/{name}");
    let mut manifest_bytes = Vec::new();
    zip.by_name(&manifest_path)
        .with_context(|| format!("skin {name:?} is not present in {}", path.display()))?
        .read_to_end(&mut manifest_bytes)?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .with_context(|| format!("decoding skin manifest {manifest_path}"))?;
    let item = manifest.get("item").unwrap_or(&manifest);
    let hash = item
        .get("data")
        .and_then(|value| value.get("hash"))
        .and_then(Value::as_str)
        .context("skin manifest has no data hash")?;
    let repository_path = format!("sonolus/repository/{hash}");
    let mut payload = Vec::new();
    zip.by_name(&repository_path)
        .with_context(|| format!("skin data payload {repository_path} is missing"))?
        .read_to_end(&mut payload)?;
    let actual = hex::encode(Sha1::digest(&payload));
    if actual != hash {
        bail!("skin data payload digest {actual} does not match {hash}");
    }
    let data: Value =
        serde_json::from_slice(&decode_payload(payload)?).context("decoding skin data JSON")?;
    let sprites = data
        .get("sprites")
        .and_then(Value::as_array)
        .context("skin data has no sprites array")?;
    let mut names = BTreeSet::new();
    for (index, sprite) in sprites.iter().enumerate() {
        let name = sprite
            .get("name")
            .and_then(Value::as_str)
            .with_context(|| format!("skin sprite {index} has no string name"))?;
        if !names.insert(name.to_owned()) {
            bail!("skin {name:?} contains a duplicate sprite name");
        }
    }
    Ok(names)
}

/// Load the available clip names from a named Sonolus effect resource.
/// The content-addressed data payload is verified before JSON decoding.
pub fn load_effect_clip_names(path: &Path, name: &str) -> Result<BTreeSet<String>> {
    load_named_resource_names(path, "effects", name, "clips")
}

/// Load names for an optional effect resource. A missing named resource yields
/// `None`; malformed present resources and I/O failures remain errors.
pub fn load_effect_clip_names_optional(
    path: &Path,
    name: &str,
) -> Result<Option<BTreeSet<String>>> {
    load_named_resource_names_optional(path, "effects", name, "clips")
}

/// Load the available effect names from a named Sonolus particle resource.
/// The content-addressed data payload is verified before JSON decoding.
pub fn load_particle_effect_names(path: &Path, name: &str) -> Result<BTreeSet<String>> {
    load_named_resource_names(path, "particles", name, "effects")
}

/// Load names for an optional particle resource. A missing named resource
/// yields `None`; malformed present resources and I/O failures remain errors.
pub fn load_particle_effect_names_optional(
    path: &Path,
    name: &str,
) -> Result<Option<BTreeSet<String>>> {
    load_named_resource_names_optional(path, "particles", name, "effects")
}

/// Load the selected effect's named audio clips from its content-addressed ZIP.
pub fn load_effect_assets(path: &Path, name: &str) -> Result<EffectAssets> {
    load_effect_assets_inner(path, name)?.context("selected effect resource is missing")
}

/// Load effect assets when present. A missing named effect resource is an
/// unavailable optional SFX resource; archive, I/O, and parsing failures remain errors.
pub fn load_effect_assets_optional(path: &Path, name: &str) -> Result<Option<EffectAssets>> {
    load_effect_assets_inner(path, name)
}

fn load_effect_assets_inner(path: &Path, name: &str) -> Result<Option<EffectAssets>> {
    let file = fs::File::open(path).with_context(|| format!("opening SCP {}", path.display()))?;
    let mut zip = ZipArchive::new(file).context("SCP is not a valid ZIP archive")?;
    let manifest_path = format!("sonolus/effects/{name}");
    let mut manifest_bytes = Vec::new();
    match zip.by_name(&manifest_path) {
        Ok(mut entry) => {
            entry.read_to_end(&mut manifest_bytes)?;
        }
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("reading {manifest_path}")),
    }
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .with_context(|| format!("decoding effect manifest {manifest_path}"))?;
    let item = manifest.get("item").unwrap_or(&manifest);
    let data = read_resource_blob(&mut zip, item, "data", "effect")?;
    let audio = read_optional_resource_blob(&mut zip, item, "audio", "effect")?;
    let data: Value =
        serde_json::from_slice(&decode_payload(data)?).context("decoding EffectData JSON")?;
    let clips = data
        .get("clips")
        .and_then(Value::as_array)
        .context("EffectData has no clips array")?;
    let mut archive = audio
        .map(|bytes| ZipArchive::new(Cursor::new(bytes)).context("effect audio is not a ZIP"))
        .transpose()?;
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
        let mut bytes = Vec::new();
        let payload = match archive.as_mut() {
            Some(archive) => match archive.by_name(filename) {
                Ok(mut entry) => {
                    entry.read_to_end(&mut bytes)?;
                    Some(bytes)
                }
                Err(zip::result::ZipError::FileNotFound) => None,
                Err(error) => {
                    return Err(error).with_context(|| {
                        format!("reading effect audio archive member {filename:?}")
                    })
                }
            },
            None => None,
        };
        if result.insert(clip_name.to_owned(), payload).is_some() {
            bail!("EffectData contains duplicate clip name {clip_name:?}");
        }
    }
    Ok(Some(EffectAssets { clips: result }))
}

/// Load a particle atlas and the effect timelines that reference its sprites.
pub fn load_particle_assets(path: &Path, name: &str) -> Result<ParticleAssets> {
    load_particle_assets_with_mode(path, name, ParticleValidationMode::Permissive)
}

/// Load particle assets when present. A missing named particle resource
/// yields `None`; malformed present resources and I/O failures remain errors.
pub fn load_particle_assets_optional(path: &Path, name: &str) -> Result<Option<ParticleAssets>> {
    load_particle_assets_with_mode_optional(path, name, ParticleValidationMode::Permissive)
}

/// Load a particle resource using an explicit validation policy. Strict mode
/// is intended for resource diagnostics; rendering should use permissive mode
/// so an isolated malformed effect does not discard valid effects or the atlas.
pub fn load_particle_assets_with_mode(
    path: &Path,
    name: &str,
    mode: ParticleValidationMode,
) -> Result<ParticleAssets> {
    load_particle_assets_with_mode_optional(path, name, mode)?
        .with_context(|| format!("particle resource {name:?} is missing"))
}

fn load_particle_assets_with_mode_optional(
    path: &Path,
    name: &str,
    mode: ParticleValidationMode,
) -> Result<Option<ParticleAssets>> {
    let file = fs::File::open(path).with_context(|| format!("opening SCP {}", path.display()))?;
    let mut zip = ZipArchive::new(file).context("SCP is not a valid ZIP archive")?;
    let manifest_path = format!("sonolus/particles/{name}");
    let mut manifest_bytes = Vec::new();
    match zip.by_name(&manifest_path) {
        Ok(mut entry) => {
            entry.read_to_end(&mut manifest_bytes)?;
        }
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("reading {manifest_path}")),
    }
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .with_context(|| format!("decoding particle manifest {manifest_path}"))?;
    let item = manifest.get("item").unwrap_or(&manifest);
    let data = read_resource_blob(&mut zip, item, "data", "particle")?;
    let texture = read_resource_blob(&mut zip, item, "texture", "particle")?;
    let data: Value =
        serde_json::from_slice(&decode_payload(data)?).context("decoding ParticleData JSON")?;
    let width = data
        .get("width")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .context("ParticleData has invalid width")?;
    let height = data
        .get("height")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .context("ParticleData has invalid height")?;
    let interpolation = data
        .get("interpolation")
        .and_then(Value::as_bool)
        .context("ParticleData has invalid interpolation flag")?;
    let sprites: Vec<ParticleSpriteAsset> = serde_json::from_value(
        data.get("sprites")
            .cloned()
            .context("ParticleData has no sprites array")?,
    )
    .context("decoding ParticleData sprites")?;
    for (index, sprite) in sprites.iter().enumerate() {
        if sprite.width == 0
            || sprite.height == 0
            || sprite.x.checked_add(sprite.width).is_none_or(|x| x > width)
            || sprite
                .y
                .checked_add(sprite.height)
                .is_none_or(|y| y > height)
        {
            bail!("ParticleData sprite {index} is outside its declared atlas");
        }
    }
    let raw_effects = data
        .get("effects")
        .and_then(Value::as_array)
        .context("ParticleData has no effects array")?;
    let mut effects = std::collections::BTreeMap::new();
    let mut warnings = Vec::new();
    let mut effect_names = BTreeSet::new();
    for (index, value) in raw_effects.iter().enumerate() {
        let effect_name = value
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("<effect {index}>"));
        if !effect_name.starts_with("<effect ") && !effect_names.insert(effect_name.clone()) {
            // Duplicate names make Watch bindings ambiguous across the
            // resource, so they remain a package-level error.
            bail!("ParticleData contains duplicate effect name {effect_name:?}");
        }
        let parsed = serde_json::from_value::<ParticleEffectData>(value.clone())
            .map_err(anyhow::Error::from)
            .and_then(|effect| {
                validate_particle_effect(&effect, sprites.len())?;
                Ok(effect)
            });
        match parsed {
            Ok(effect) => {
                effects.insert(effect.name.clone(), effect);
            }
            Err(error) => {
                let reason = format!("{error:#}");
                if mode == ParticleValidationMode::Strict {
                    bail!("particle effect {effect_name:?} is invalid: {reason}");
                }
                warnings.push(ParticleResourceWarning {
                    resource_name: name.to_owned(),
                    effect_name,
                    reason,
                });
            }
        }
    }
    let (texture_width, texture_height, rgba) = decode_png_rgba(&texture)?;
    if texture_width != width || texture_height != height {
        bail!("particle texture dimensions do not match ParticleData");
    }
    Ok(Some(ParticleAssets {
        width,
        height,
        interpolation,
        rgba,
        sprites,
        effects,
        warnings,
    }))
}

fn validate_particle_effect(effect: &ParticleEffectData, sprite_count: usize) -> Result<()> {
    if effect.name.is_empty() {
        bail!("ParticleData effect name cannot be empty");
    }
    for output in ["x1", "x2", "x3", "x4", "y1", "y2", "y3", "y4"] {
        if !effect.transform.contains_key(output) {
            bail!(
                "particle effect {:?} has no transform expression for {output}",
                effect.name
            );
        }
    }
    for (output, expression) in &effect.transform {
        if !matches!(
            output.as_str(),
            "x1" | "x2" | "x3" | "x4" | "y1" | "y2" | "y3" | "y4"
        ) {
            bail!(
                "particle effect {:?} has unsupported transform output {output:?}",
                effect.name
            );
        }
        if expression
            .values()
            .any(|coefficient| !coefficient.is_finite())
        {
            bail!(
                "particle effect {:?} has a non-finite transform coefficient",
                effect.name
            );
        }
        validate_particle_expression(effect, expression.keys())?;
    }
    // Start values outside [0, 1] are kept: authored resources use them for
    // delayed or already-running particles, and playback timing handles both.
    // Only values that are not real numbers are rejected.
    for (group_index, group) in effect.groups.iter().enumerate() {
        for (particle_index, particle) in group.particles.iter().enumerate() {
            if !particle.start.is_finite() {
                bail!(
                    "particle group {group_index} particle {particle_index} start is non-finite ({})",
                    particle.start
                );
            }
        }
    }
    for (group_index, group) in effect.groups.iter().enumerate() {
        for (particle_index, particle) in group.particles.iter().enumerate() {
            if particle.sprite >= sprite_count {
                bail!(
                    "particle group {group_index} particle {particle_index} references missing sprite {}",
                    particle.sprite,
                );
            }
            if !particle.duration.is_finite() {
                bail!(
                    "particle group {group_index} particle {particle_index} duration is non-finite ({})",
                    particle.duration
                );
            }
            // Keep accepting durations beyond the normalized loop interval:
            // ParticleData may describe a particle tail that outlives its
            // effect interval, and the runtime evaluator deliberately handles
            // that lifecycle. `start`, in contrast, is an effect-relative
            // spawn point and must be within the normalized interval.
            if particle.duration < 0.0 {
                bail!(
                    "particle group {group_index} particle {particle_index} duration={} is negative",
                    particle.duration
                );
            }
            parse_background_color(&particle.color, false).with_context(|| {
                format!("particle group {group_index} particle {particle_index} has invalid color")
            })?;
            for property in [
                &particle.x,
                &particle.y,
                &particle.w,
                &particle.h,
                &particle.r,
                &particle.a,
            ] {
                if property
                    .from
                    .values()
                    .chain(property.to.values())
                    .any(|v| !v.is_finite())
                {
                    bail!(
                        "particle group {group_index} particle {particle_index} has a non-finite expression"
                    );
                }
                validate_particle_expression(
                    effect,
                    property.from.keys().chain(property.to.keys()),
                )?;
                if let Some(ease) = &property.ease {
                    if !matches!(
                        ease.as_str(),
                        "linear"
                            | "none"
                            | "inSine"
                            | "outSine"
                            | "inOutSine"
                            | "outInSine"
                            | "inQuad"
                            | "outQuad"
                            | "inOutQuad"
                            | "outInQuad"
                            | "inCubic"
                            | "outCubic"
                            | "inOutCubic"
                            | "outInCubic"
                            | "inQuart"
                            | "outQuart"
                            | "inOutQuart"
                            | "outInQuart"
                            | "inQuint"
                            | "outQuint"
                            | "inOutQuint"
                            | "outInQuint"
                            | "inExpo"
                            | "outExpo"
                            | "inOutExpo"
                            | "outInExpo"
                            | "inCirc"
                            | "outCirc"
                            | "inOutCirc"
                            | "outInCirc"
                            | "inBack"
                            | "outBack"
                            | "inOutBack"
                            | "outInBack"
                            | "inElastic"
                            | "outElastic"
                            | "inOutElastic"
                            | "outInElastic"
                    ) {
                        bail!(
                            "particle effect {:?} uses unsupported easing {ease:?}",
                            effect.name
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

fn validate_particle_expression<'a>(
    effect: &ParticleEffectData,
    mut variables: impl Iterator<Item = &'a String>,
) -> Result<()> {
    let supported = |name: &str| {
        matches!(
            name,
            "c" | "x1" | "x2" | "x3" | "x4" | "y1" | "y2" | "y3" | "y4"
        ) || (1..=8).any(|index| {
            name == format!("r{index}")
                || name == format!("sinr{index}")
                || name == format!("cosr{index}")
        })
    };
    if let Some(name) = variables.find(|name| !supported(name)) {
        bail!(
            "particle effect {:?} uses unsupported expression variable {name:?}",
            effect.name
        );
    }
    Ok(())
}

fn load_named_resource_names(
    path: &Path,
    category: &str,
    name: &str,
    collection: &str,
) -> Result<BTreeSet<String>> {
    load_named_resource_names_optional(path, category, name, collection)?
        .with_context(|| format!("{category} resource {name:?} is missing"))
}

fn load_named_resource_names_optional(
    path: &Path,
    category: &str,
    name: &str,
    collection: &str,
) -> Result<Option<BTreeSet<String>>> {
    let file = fs::File::open(path).with_context(|| format!("opening SCP {}", path.display()))?;
    let mut zip = ZipArchive::new(file).context("SCP is not a valid ZIP archive")?;
    let manifest_path = format!("sonolus/{category}/{name}");
    let mut manifest_bytes = Vec::new();
    match zip.by_name(&manifest_path) {
        Ok(mut entry) => {
            entry.read_to_end(&mut manifest_bytes)?;
        }
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("reading {manifest_path}")),
    }
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .with_context(|| format!("decoding resource manifest {manifest_path}"))?;
    let item = manifest.get("item").unwrap_or(&manifest);
    let hash = item
        .get("data")
        .and_then(|value| value.get("hash"))
        .and_then(Value::as_str)
        .context("resource manifest has no data hash")?;
    let repository_path = format!("sonolus/repository/{hash}");
    let mut payload = Vec::new();
    zip.by_name(&repository_path)
        .with_context(|| format!("resource data payload {repository_path} is missing"))?
        .read_to_end(&mut payload)?;
    let actual = hex::encode(Sha1::digest(&payload));
    if actual != hash {
        bail!("resource data payload digest {actual} does not match {hash}");
    }
    let data: Value =
        serde_json::from_slice(&decode_payload(payload)?).context("decoding resource data JSON")?;
    let entries = data
        .get(collection)
        .and_then(Value::as_array)
        .with_context(|| format!("resource data has no {collection} array"))?;
    let mut names = BTreeSet::new();
    for (index, entry) in entries.iter().enumerate() {
        if let Some(entry_name) = entry.get("name").and_then(Value::as_str) {
            if !names.insert(entry_name.to_owned()) {
                bail!("resource data contains duplicate {collection} name {entry_name:?}");
            }
        } else {
            bail!("{category} resource entry {index} has no string name");
        }
    }
    Ok(Some(names))
}

/// Load and verify the selected skin's data and texture from an SCP archive.
pub fn load_skin_assets(path: &Path, name: &str) -> Result<SkinAssets> {
    let file = fs::File::open(path).with_context(|| format!("opening SCP {}", path.display()))?;
    let mut zip = ZipArchive::new(file).context("SCP is not a valid ZIP archive")?;
    let manifest_path = format!("sonolus/skins/{name}");
    let mut manifest_bytes = Vec::new();
    zip.by_name(&manifest_path)
        .with_context(|| format!("skin {name:?} is not present in {}", path.display()))?
        .read_to_end(&mut manifest_bytes)?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .with_context(|| format!("decoding skin manifest {manifest_path}"))?;
    let item = manifest.get("item").unwrap_or(&manifest);
    let data = read_skin_blob(&mut zip, item, "data")?;
    let texture = read_skin_blob(&mut zip, item, "texture")?;
    let data: Value =
        serde_json::from_slice(&decode_payload(data)?).context("decoding skin data JSON")?;
    let width = data
        .get("width")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .context("skin data has invalid width")?;
    let height = data
        .get("height")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .context("skin data has invalid height")?;
    let interpolation = data
        .get("interpolation")
        .and_then(Value::as_bool)
        .context("skin data has invalid interpolation flag")?;
    let sprite_values = data
        .get("sprites")
        .and_then(Value::as_array)
        .context("skin data has no sprites array")?;
    let mut sprites = std::collections::BTreeMap::new();
    for (index, value) in sprite_values.iter().enumerate() {
        let sprite_name = value
            .get("name")
            .and_then(Value::as_str)
            .with_context(|| format!("skin sprite {index} has no string name"))?;
        let coordinate = |key: &str| -> Result<u32> {
            value
                .get(key)
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .with_context(|| format!("skin sprite {sprite_name:?} has invalid {key}"))
        };
        let x = coordinate("x")?;
        let y = coordinate("y")?;
        let sprite_width = coordinate("w")?;
        let sprite_height = coordinate("h")?;
        let transform = parse_skin_transform(value.get("transform"), sprite_name)?;
        let end_x = x
            .checked_add(sprite_width)
            .context("sprite x range overflow")?;
        let end_y = y
            .checked_add(sprite_height)
            .context("sprite y range overflow")?;
        if sprite_width == 0 || sprite_height == 0 || end_x > width || end_y > height {
            bail!("skin sprite {sprite_name:?} rectangle is outside the declared atlas");
        }
        let sprite = SkinSpriteAsset {
            x,
            y,
            width: sprite_width,
            height: sprite_height,
            transform,
        };
        if sprites.insert(sprite_name.to_owned(), sprite).is_some() {
            bail!("skin contains duplicate sprite name {sprite_name:?}");
        }
    }
    let (texture_width, texture_height, rgba) = decode_png_rgba(&texture)?;
    if texture_width != width || texture_height != height {
        bail!(
            "skin texture is {texture_width}x{texture_height}, SkinData declares {width}x{height}"
        );
    }
    Ok(SkinAssets {
        width,
        height,
        interpolation,
        rgba,
        sprites,
    })
}

const NATIVE_SKIN_CACHE_MAX_ENTRIES: usize = 4;
const NATIVE_SKIN_CACHE_MAX_BYTES: usize = 256 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq, Hash)]
struct SkinDecodeCacheKey {
    path: PathBuf,
    name: String,
    length: u64,
    modified: SystemTime,
}

struct CachedSkinAssets {
    assets: Arc<SkinAssets>,
    bytes: usize,
    last_used: u64,
}

#[derive(Default)]
struct SkinDecodeCache {
    entries: HashMap<SkinDecodeCacheKey, CachedSkinAssets>,
    retained_bytes: usize,
    clock: u64,
}

impl SkinDecodeCache {
    fn get(&mut self, key: &SkinDecodeCacheKey) -> Option<Arc<SkinAssets>> {
        self.clock = self.clock.wrapping_add(1);
        let tick = self.clock;
        let entry = self.entries.get_mut(key)?;
        entry.last_used = tick;
        Some(Arc::clone(&entry.assets))
    }

    fn insert(&mut self, key: SkinDecodeCacheKey, assets: Arc<SkinAssets>) {
        let bytes = assets.rgba.len();
        if bytes > NATIVE_SKIN_CACHE_MAX_BYTES {
            return;
        }
        while self.entries.len() >= NATIVE_SKIN_CACHE_MAX_ENTRIES
            || self.retained_bytes.saturating_add(bytes) > NATIVE_SKIN_CACHE_MAX_BYTES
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
            CachedSkinAssets {
                assets,
                bytes,
                last_used: self.clock,
            },
        );
    }
}

static DECODED_NATIVE_SKINS: OnceLock<Mutex<SkinDecodeCache>> = OnceLock::new();

/// Reuse a prepared atlas across desktop frame sessions. The bounded cache
/// covers the default NxSk and explicitly selected custom skins alike; its
/// metadata key invalidates entries when an archive is replaced in place.
pub fn load_cached_skin_assets(path: &Path, name: &str) -> Result<Arc<SkinAssets>> {
    let path = path
        .canonicalize()
        .with_context(|| format!("resolving skin archive {}", path.display()))?;
    let metadata = fs::metadata(&path)
        .with_context(|| format!("inspecting skin archive {}", path.display()))?;
    let key = SkinDecodeCacheKey {
        path: path.clone(),
        name: name.to_owned(),
        length: metadata.len(),
        modified: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
    };
    let cache = DECODED_NATIVE_SKINS.get_or_init(|| Mutex::new(SkinDecodeCache::default()));
    let mut cache = cache
        .lock()
        .map_err(|_| anyhow!("skin decode cache lock poisoned"))?;
    if let Some(skin) = cache.get(&key) {
        return Ok(skin);
    }
    drop(cache);

    let skin = Arc::new(load_skin_assets(&path, name)?);
    let mut cache = DECODED_NATIVE_SKINS
        .get_or_init(|| Mutex::new(SkinDecodeCache::default()))
        .lock()
        .map_err(|_| anyhow!("skin decode cache lock poisoned"))?;
    // Multiple preview sessions can request the same cold atlas concurrently.
    // Keep and return the first resident allocation once the decode finishes.
    if let Some(cached) = cache.get(&key) {
        return Ok(cached);
    }
    cache.insert(key, Arc::clone(&skin));
    Ok(skin)
}

/// Keep the existing NxSk loader name for callers that specifically select
/// the pinned default package.
pub fn load_bundled_next_sekai_skin(path: &Path, name: &str) -> Result<Arc<SkinAssets>> {
    if name != NEXT_SEKAI_SKIN_NAME {
        return load_skin_assets(path, name).map(Arc::new);
    }
    load_cached_skin_assets(path, name)
}

/// Load a named Sonolus background image and its data/configuration from an SCP.
/// Every content-addressed payload is SHA-1 verified before decoding.
pub fn load_background_assets(path: &Path, name: &str) -> Result<BackgroundAssets> {
    load_background_assets_optional(path, name)?
        .with_context(|| format!("background {name:?} is not present in {}", path.display()))
}

/// Load a named Sonolus background when present. A missing named background
/// yields `None`; malformed present resources and I/O failures remain errors.
pub fn load_background_assets_optional(
    path: &Path,
    name: &str,
) -> Result<Option<BackgroundAssets>> {
    let file = fs::File::open(path).with_context(|| format!("opening SCP {}", path.display()))?;
    let mut zip = ZipArchive::new(file).context("SCP is not a valid ZIP archive")?;
    let manifest_path = format!("sonolus/backgrounds/{name}");
    let mut manifest_bytes = Vec::new();
    match zip.by_name(&manifest_path) {
        Ok(mut entry) => {
            entry.read_to_end(&mut manifest_bytes)?;
        }
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("reading {manifest_path}")),
    }
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .with_context(|| format!("decoding background manifest {manifest_path}"))?;
    let item = manifest.get("item").unwrap_or(&manifest);
    let data = read_background_blob(&mut zip, item, "data")?;
    let image = read_background_blob(&mut zip, item, "image")?;
    let configuration = read_background_blob(&mut zip, item, "configuration")?;
    let data: BackgroundData =
        serde_json::from_slice(&decode_payload(data)?).context("decoding BackgroundData JSON")?;
    let configuration: BackgroundConfiguration =
        serde_json::from_slice(&decode_payload(configuration)?)
            .context("decoding BackgroundConfiguration JSON")?;
    if !configuration.blur.is_finite() || !(0.0..=1.0).contains(&configuration.blur) {
        bail!("background blur must be finite and in 0..=1");
    }
    let (width, height, rgba) = decode_png_rgba(&image)?;
    let natural_aspect = f64::from(width) / f64::from(height);
    let _ = data.runtime_quad(1.0, natural_aspect)?;
    parse_background_color(&data.color, false)?;
    parse_background_color(&configuration.mask, true)?;
    Ok(Some(BackgroundAssets {
        width,
        height,
        rgba,
        data,
        configuration,
    }))
}

/// Resolve only the Runtime Background quad inputs. This verifies and decodes
/// the selected background metadata, but reads only the PNG dimensions instead
/// of decoding/uploading its pixels. Event-only export passes use this to keep
/// Watch initialization identical without preparing a framebuffer.
pub fn load_background_runtime_quad(
    path: &Path,
    name: &str,
    screen_aspect_ratio: f64,
) -> Result<[[f64; 2]; 4]> {
    load_background_runtime_quad_optional(path, name, screen_aspect_ratio)?
        .with_context(|| format!("background {name:?} is not present in {}", path.display()))
}

/// Resolve Runtime Background quad inputs when the named background exists.
/// Missing named backgrounds yield `None`; malformed present resources remain errors.
pub fn load_background_runtime_quad_optional(
    path: &Path,
    name: &str,
    screen_aspect_ratio: f64,
) -> Result<Option<[[f64; 2]; 4]>> {
    background_runtime_quad_inner(path, name, screen_aspect_ratio, None)
}

/// Runtime Background quad for a background whose image is replaced by a generated image of
/// `style`. The layout and the image shape come from the style, as in
/// `background_jacket::replace_background_image`.
pub fn load_background_runtime_quad_replaced(
    path: &Path,
    name: &str,
    screen_aspect_ratio: f64,
    style: crate::background_gen::BackgroundStyle,
) -> Result<[[f64; 2]; 4]> {
    background_runtime_quad_inner(path, name, screen_aspect_ratio, Some(style))?
        .with_context(|| format!("background {name:?} is not present in {}", path.display()))
}

fn background_runtime_quad_inner(
    path: &Path,
    name: &str,
    screen_aspect_ratio: f64,
    replacement_style: Option<crate::background_gen::BackgroundStyle>,
) -> Result<Option<[[f64; 2]; 4]>> {
    let file = fs::File::open(path).with_context(|| format!("opening SCP {}", path.display()))?;
    let mut zip = ZipArchive::new(file).context("SCP is not a valid ZIP archive")?;
    let manifest_path = format!("sonolus/backgrounds/{name}");
    let mut manifest_bytes = Vec::new();
    match zip.by_name(&manifest_path) {
        Ok(mut entry) => {
            entry.read_to_end(&mut manifest_bytes)?;
        }
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(error).with_context(|| format!("reading {manifest_path}")),
    }
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .with_context(|| format!("decoding background manifest {manifest_path}"))?;
    let item = manifest.get("item").unwrap_or(&manifest);
    let data = read_background_blob(&mut zip, item, "data")?;
    let image = read_background_blob(&mut zip, item, "image")?;
    let configuration = read_background_blob(&mut zip, item, "configuration")?;
    let mut data: BackgroundData =
        serde_json::from_slice(&decode_payload(data)?).context("decoding BackgroundData JSON")?;
    let configuration: BackgroundConfiguration =
        serde_json::from_slice(&decode_payload(configuration)?)
            .context("decoding BackgroundConfiguration JSON")?;
    if !configuration.blur.is_finite() || !(0.0..=1.0).contains(&configuration.blur) {
        bail!("background blur must be finite and in 0..=1");
    }
    let (width, height) = png_dimensions(&image)?;
    parse_background_color(&data.color, false)?;
    parse_background_color(&configuration.mask, true)?;
    let natural_aspect = match replacement_style {
        Some(style) => {
            // Same layout as `background_jacket::replace_background_image`.
            let layout = style.layout();
            data.aspect_ratio = layout.aspect_ratio;
            data.fit = layout.fit.to_owned();
            data.scale_x = layout.scale_x;
            data.scale_y = layout.scale_y;
            let (generated_width, generated_height) = style.output_size();
            f64::from(generated_width) / f64::from(generated_height)
        }
        None => f64::from(width) / f64::from(height),
    };
    data.runtime_quad(screen_aspect_ratio, natural_aspect)
        .map(Some)
}

fn png_dimensions(data: &[u8]) -> Result<(u32, u32)> {
    const HEADER: &[u8; 16] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    if data.len() < 24 || !data.starts_with(HEADER) {
        bail!("background image has no valid PNG IHDR header");
    }
    let width = u32::from_be_bytes(data[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(data[20..24].try_into().unwrap());
    if width == 0 || height == 0 {
        bail!("background image dimensions must be nonzero");
    }
    Ok((width, height))
}

fn read_background_blob(
    zip: &mut ZipArchive<fs::File>,
    item: &Value,
    role: &str,
) -> Result<Vec<u8>> {
    let hash = item
        .get(role)
        .and_then(|value| value.get("hash"))
        .and_then(Value::as_str)
        .with_context(|| format!("background manifest has no {role} hash"))?;
    let repository_path = format!("sonolus/repository/{hash}");
    let mut payload = Vec::new();
    zip.by_name(&repository_path)
        .with_context(|| format!("background {role} payload {repository_path} is missing"))?
        .read_to_end(&mut payload)?;
    let actual = hex::encode(Sha1::digest(&payload));
    if actual != hash {
        bail!("background {role} payload digest {actual} does not match {hash}");
    }
    Ok(payload)
}

pub(crate) fn parse_background_color(color: &str, allow_alpha: bool) -> Result<[u8; 4]> {
    let digits = color
        .strip_prefix('#')
        .context("background color must start with #")?;
    let (r, g, b, a) = match digits.len() {
        3 => {
            let values = digits
                .chars()
                .map(|c| c.to_digit(16).map(|n| (n * 17) as u8))
                .collect::<Option<Vec<_>>>()
                .context("invalid short background color")?;
            (values[0], values[1], values[2], 255)
        }
        4 if allow_alpha => {
            let values = digits
                .chars()
                .map(|c| c.to_digit(16).map(|n| (n * 17) as u8))
                .collect::<Option<Vec<_>>>()
                .context("invalid short background mask color")?;
            (values[0], values[1], values[2], values[3])
        }
        6 => {
            let values = (0..3)
                .map(|i| u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).ok())
                .collect::<Option<Vec<_>>>()
                .context("invalid background color")?;
            (values[0], values[1], values[2], 255)
        }
        8 if allow_alpha => {
            let values = (0..4)
                .map(|i| u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).ok())
                .collect::<Option<Vec<_>>>()
                .context("invalid background mask color")?;
            (values[0], values[1], values[2], values[3])
        }
        _ => bail!("unsupported background color format {color:?}"),
    };
    Ok([r, g, b, a])
}

fn read_resource_blob(
    zip: &mut ZipArchive<fs::File>,
    item: &Value,
    role: &str,
    resource_kind: &str,
) -> Result<Vec<u8>> {
    let hash = item
        .get(role)
        .and_then(|value| value.get("hash"))
        .and_then(Value::as_str)
        .with_context(|| format!("{resource_kind} manifest has no {role} hash"))?;
    let repository_path = format!("sonolus/repository/{hash}");
    let mut payload = Vec::new();
    zip.by_name(&repository_path)
        .with_context(|| format!("{resource_kind} {role} payload {repository_path} is missing"))?
        .read_to_end(&mut payload)?;
    let actual = hex::encode(Sha1::digest(&payload));
    if actual != hash {
        bail!("{resource_kind} {role} payload digest {actual} does not match {hash}");
    }
    Ok(payload)
}

fn read_optional_resource_blob(
    zip: &mut ZipArchive<fs::File>,
    item: &Value,
    role: &str,
    resource_kind: &str,
) -> Result<Option<Vec<u8>>> {
    let Some(resource) = item.get(role) else {
        return Ok(None);
    };
    let hash = resource
        .get("hash")
        .and_then(Value::as_str)
        .with_context(|| format!("{resource_kind} manifest has invalid {role} reference"))?;
    let repository_path = format!("sonolus/repository/{hash}");
    let mut payload = Vec::new();
    match zip.by_name(&repository_path) {
        Ok(mut entry) => {
            entry.read_to_end(&mut payload)?;
        }
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| {
                format!("reading {resource_kind} {role} payload {repository_path}")
            })
        }
    }
    let actual = hex::encode(Sha1::digest(&payload));
    if actual != hash {
        bail!("resource {role} payload digest {actual} does not match {hash}");
    }
    Ok(Some(payload))
}

fn read_skin_blob(zip: &mut ZipArchive<fs::File>, item: &Value, role: &str) -> Result<Vec<u8>> {
    let hash = item
        .get(role)
        .and_then(|value| value.get("hash"))
        .and_then(Value::as_str)
        .with_context(|| format!("skin manifest has no {role} hash"))?;
    let repository_path = format!("sonolus/repository/{hash}");
    let mut payload = Vec::new();
    zip.by_name(&repository_path)
        .with_context(|| format!("skin {role} payload {repository_path} is missing"))?
        .read_to_end(&mut payload)?;
    let actual = hex::encode(Sha1::digest(&payload));
    if actual != hash {
        bail!("skin {role} payload digest {actual} does not match {hash}");
    }
    Ok(payload)
}

fn parse_skin_transform(value: Option<&Value>, name: &str) -> Result<[[f64; 8]; 8]> {
    let value = value.with_context(|| format!("skin sprite {name:?} has no transform"))?;
    let keys = ["x1", "y1", "x2", "y2", "x3", "y3", "x4", "y4"];
    let mut matrix = [[0.0; 8]; 8];
    for (output, key) in keys.iter().enumerate() {
        let expression = value
            .get(key)
            .and_then(Value::as_object)
            .with_context(|| format!("skin sprite {name:?} transform has no {key} expression"))?;
        for (input, input_key) in keys.iter().enumerate() {
            if let Some(coefficient) = expression.get(*input_key) {
                let coefficient = coefficient.as_f64().with_context(|| {
                    format!("skin sprite {name:?} transform coefficient {key}.{input_key} is not numeric")
                })?;
                if !coefficient.is_finite() {
                    bail!("skin sprite {name:?} transform has a non-finite coefficient");
                }
                matrix[output][input] = coefficient;
            }
        }
    }
    Ok(matrix)
}

fn decode_png_rgba(data: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if !data.starts_with(SIGNATURE) {
        bail!("skin texture is not a PNG image");
    }
    let mut cursor = 8usize;
    let (mut width, mut height, mut color_type) = (0u32, 0u32, 255u8);
    let mut bit_depth = 0u8;
    let mut interlace = 0u8;
    let (mut palette, mut transparency, mut compressed) = (Vec::new(), Vec::new(), Vec::new());
    let mut ended = false;
    while cursor < data.len() {
        let header_end = cursor.checked_add(8).context("PNG chunk header overflow")?;
        let header = data
            .get(cursor..header_end)
            .context("truncated PNG chunk header")?;
        let length = u32::from_be_bytes(header[0..4].try_into().unwrap()) as usize;
        let kind = &header[4..8];
        let chunk_end = header_end
            .checked_add(length)
            .and_then(|n| n.checked_add(4))
            .context("PNG chunk size overflow")?;
        let chunk = data
            .get(header_end..chunk_end)
            .context("truncated PNG chunk")?;
        let payload = &chunk[..length];
        match kind {
            b"IHDR" => {
                if length != 13 || width != 0 {
                    bail!("invalid PNG IHDR chunk");
                }
                width = u32::from_be_bytes(payload[0..4].try_into().unwrap());
                height = u32::from_be_bytes(payload[4..8].try_into().unwrap());
                bit_depth = payload[8];
                color_type = payload[9];
                if payload[10] != 0 || payload[11] != 0 {
                    bail!("unsupported PNG compression or filter method");
                }
                interlace = payload[12];
            }
            b"PLTE" => palette.extend_from_slice(payload),
            b"tRNS" => transparency.extend_from_slice(payload),
            b"IDAT" => compressed.extend_from_slice(payload),
            b"IEND" => {
                ended = true;
                break;
            }
            _ => {}
        }
        cursor = chunk_end;
    }
    if !ended || width == 0 || height == 0 {
        bail!("PNG is missing a valid image header or IEND chunk");
    }
    if bit_depth != 8 || interlace != 0 {
        bail!("skin PNG must use 8-bit non-interlaced samples");
    }
    if width > 16384 || height > 16384 {
        bail!("skin PNG dimensions exceed 16384x16384");
    }
    let channels = match color_type {
        0 | 3 => 1usize,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => bail!("unsupported PNG color type {color_type}"),
    };
    if color_type == 3 && (palette.is_empty() || palette.len() % 3 != 0) {
        bail!("indexed PNG has an invalid palette");
    }
    let row_bytes = (width as usize)
        .checked_mul(channels)
        .context("PNG row size overflow")?;
    let filtered_size = row_bytes
        .checked_add(1)
        .and_then(|stride| stride.checked_mul(height as usize))
        .context("PNG image size overflow")?;
    let rgba_size = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .context("PNG RGBA image size overflow")?;
    if rgba_size > 512 * 1024 * 1024 {
        bail!("decoded skin texture exceeds 512 MiB");
    }
    let decoder = ZlibDecoder::new(Cursor::new(compressed));
    let mut filtered = Vec::with_capacity(filtered_size);
    decoder
        .take(filtered_size as u64 + 1)
        .read_to_end(&mut filtered)
        .context("decompressing PNG image data")?;
    if filtered.len() != filtered_size {
        bail!("PNG image data has an unexpected decompressed length");
    }
    let mut raw = vec![0u8; row_bytes * height as usize];
    for y in 0..height as usize {
        let source_start = y * (row_bytes + 1);
        let filter = filtered[source_start];
        let source = &filtered[source_start + 1..source_start + 1 + row_bytes];
        let row_start = y * row_bytes;
        for x in 0..row_bytes {
            let left = if x >= channels {
                raw[row_start + x - channels]
            } else {
                0
            };
            let above = if y > 0 {
                raw[row_start - row_bytes + x]
            } else {
                0
            };
            let upper_left = if y > 0 && x >= channels {
                raw[row_start - row_bytes + x - channels]
            } else {
                0
            };
            let predictor = match filter {
                0 => 0,
                1 => left,
                2 => above,
                3 => ((u16::from(left) + u16::from(above)) / 2) as u8,
                4 => paeth(left, above, upper_left),
                _ => bail!("PNG row uses invalid filter {filter}"),
            };
            raw[row_start + x] = source[x].wrapping_add(predictor);
        }
    }
    let mut rgba = vec![0u8; rgba_size];
    for (pixel, source) in raw.chunks_exact(channels).enumerate() {
        let target = pixel * 4;
        match color_type {
            0 => {
                rgba[target..target + 3].fill(source[0]);
                rgba[target + 3] = if transparency.len() >= 2
                    && u16::from_be_bytes([transparency[0], transparency[1]])
                        == u16::from(source[0])
                {
                    0
                } else {
                    255
                };
            }
            2 => {
                rgba[target..target + 3].copy_from_slice(source);
                rgba[target + 3] = if transparency.len() >= 6
                    && (0..3).all(|c| {
                        u16::from_be_bytes([transparency[c * 2], transparency[c * 2 + 1]])
                            == u16::from(source[c])
                    }) {
                    0
                } else {
                    255
                };
            }
            3 => {
                let palette_index = usize::from(source[0]);
                let color = palette
                    .get(palette_index * 3..palette_index * 3 + 3)
                    .context("PNG palette index is out of range")?;
                rgba[target..target + 3].copy_from_slice(color);
                rgba[target + 3] = transparency.get(palette_index).copied().unwrap_or(255);
            }
            4 => {
                rgba[target..target + 3].fill(source[0]);
                rgba[target + 3] = source[1];
            }
            6 => rgba[target..target + 4].copy_from_slice(source),
            _ => unreachable!(),
        }
    }
    Ok((width, height, rgba))
}

fn paeth(left: u8, above: u8, upper_left: u8) -> u8 {
    let left = i32::from(left);
    let above = i32::from(above);
    let upper_left = i32::from(upper_left);
    let estimate = left + above - upper_left;
    let left_distance = (estimate - left).abs();
    let above_distance = (estimate - above).abs();
    let upper_left_distance = (estimate - upper_left).abs();
    if left_distance <= above_distance && left_distance <= upper_left_distance {
        left as u8
    } else if above_distance <= upper_left_distance {
        above as u8
    } else {
        upper_left as u8
    }
}

pub fn verify_scp_references(path: &Path) -> Result<Vec<String>> {
    let file = fs::File::open(path)?;
    let mut zip = ZipArchive::new(file)?;
    let mut issues = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name().to_string();
        let parts: Vec<_> = name.split('/').collect();
        if parts.len() != 3
            || parts[0] != "sonolus"
            || parts[2].is_empty()
            || parts[2] == "list"
            || ![
                "skins",
                "backgrounds",
                "effects",
                "particles",
                "engines",
                "levels",
            ]
            .contains(&parts[1])
        {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        drop(entry);
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let item = v.get("item").unwrap_or(&v);
        if let Some(obj) = item.as_object() {
            for (role, val) in obj {
                if let Some(hash) = val.get("hash").and_then(Value::as_str) {
                    let repo = format!("sonolus/repository/{hash}");
                    if zip.by_name(&repo).is_err() {
                        issues.push(format!("{name} {role} references missing {repo}"));
                        continue;
                    }
                    let mut r = zip.by_name(&repo)?;
                    let mut data = Vec::new();
                    r.read_to_end(&mut data)?;
                    let actual = hex::encode(Sha1::digest(data));
                    if actual != hash {
                        issues.push(format!("{repo} digest is {actual}, expected {hash}"));
                    }
                }
            }
        }
    }
    Ok(issues)
}

#[cfg(test)]
mod particle_resource_tests {
    use super::*;
    use crate::{particles, runtime::ParticleEffectInstance};
    use std::{collections::BTreeMap, path::PathBuf};

    fn fixture() -> Option<PathBuf> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("TestingSuite")
            .join("proseka_official+2.scp");
        path.is_file().then_some(path)
    }

    #[test]
    fn toasted_bread_keeps_particles_that_start_outside_the_unit_range() {
        let Some(path) = fixture() else {
            eprintln!("skipping fixture-backed particle test: local TestingSuite/proseka_official+2.scp is unavailable");
            return;
        };
        let assets = load_particle_assets(&path, "toasted-bread-st").unwrap();
        let effect = &assets.effects["#NOTE_CIRCULAR_HOLD_GREEN"];
        assert!(effect
            .groups
            .iter()
            .flat_map(|group| &group.particles)
            .any(|particle| particle.start > 1.0));
    }

    #[test]
    fn particle_start_accepts_any_finite_value() {
        let mut effect: ParticleEffectData = serde_json::from_value(serde_json::json!({
            "name": "synthetic",
            "transform": {
                "x1": {"x1": 1}, "x2": {"x2": 1}, "x3": {"x3": 1}, "x4": {"x4": 1},
                "y1": {"y1": 1}, "y2": {"y2": 1}, "y3": {"y3": 1}, "y4": {"y4": 1}
            },
            "groups": [{"count": 1, "particles": [{
                "sprite": 0, "color": "#ffffff", "start": 1.28, "duration": 0.5,
                "x": {"from": {}, "to": {}, "ease": "linear"},
                "y": {"from": {}, "to": {}, "ease": "linear"},
                "w": {"from": {}, "to": {}, "ease": "linear"},
                "h": {"from": {}, "to": {}, "ease": "linear"},
                "r": {"from": {}, "to": {}, "ease": "linear"},
                "a": {"from": {}, "to": {}, "ease": "linear"}
            }]}]
        }))
        .unwrap();
        validate_particle_effect(&effect, 1).unwrap();
        effect.groups[0].particles[0].start = -0.5;
        validate_particle_effect(&effect, 1).unwrap();
        effect.groups[0].particles[0].start = f64::NAN;
        let error = validate_particle_effect(&effect, 1)
            .unwrap_err()
            .to_string();
        assert!(error.contains("non-finite"), "{error}");
    }

    #[test]
    fn valid_toasted_bread_effects_still_produce_particle_draws() {
        let Some(path) = fixture() else {
            eprintln!("skipping fixture-backed particle test: local TestingSuite/proseka_official+2.scp is unavailable");
            return;
        };
        let assets = load_particle_assets(&path, "toasted-bread-st").unwrap();
        let corners = [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]];
        let mut rendered_effects = Vec::new();

        for (name, effect) in &assets.effects {
            let Some(particle) = effect
                .groups
                .iter()
                .flat_map(|group| &group.particles)
                .find(|particle| particle.duration > 0.0)
            else {
                continue;
            };
            let time = particle.start + (particle.duration * 0.5).min(0.01);
            let bindings = BTreeMap::from([(7, name.clone())]);
            let instances = [ParticleEffectInstance {
                instance_id: 1,
                effect_id: 7,
                corners,
                spawned_at: 0.0,
                duration: 1.0,
                is_looped: false,
            }];
            if !particles::render_instances(&assets, &bindings, &instances, time)
                .unwrap()
                .is_empty()
            {
                rendered_effects.push(name.clone());
                if rendered_effects.len() == 2 {
                    break;
                }
            }
        }

        assert_eq!(
            rendered_effects.len(),
            2,
            "only rendered {rendered_effects:?}"
        );
    }
}

#[cfg(test)]
mod engine_archive_case_tests {
    use super::*;
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn engine_archive(rom_member: &str) -> Vec<u8> {
        engine_archive_with_rom(rom_member, b"rom-payload")
    }

    fn engine_archive_with_rom(rom_member: &str, rom_payload: &[u8]) -> Vec<u8> {
        engine_archive_with_members(&[
            ("ENGINE.JSON", br#"{"skin_name":"default-skin"}"#.as_slice()),
            ("engineconfiguration", br#"{}"#.as_slice()),
            ("enginewatchdata", br#"{"nodes":[]}"#.as_slice()),
            (rom_member, rom_payload),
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

    #[test]
    fn zip_engine_loader_matches_member_basename_without_case_assumptions() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("engine.zip");
        fs::write(&path, engine_archive("nested\\ROM")).unwrap();

        let package = load_engine(&path).unwrap();
        assert_eq!(package.rom, b"rom-payload");
    }

    #[test]
    fn zip_engine_loader_rejects_duplicate_case_insensitive_member_basenames() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("ambiguous-engine.zip");
        fs::write(
            &path,
            engine_archive_with_members(&[
                ("ENGINE.JSON", br#"{"skin_name":"default-skin"}"#.as_slice()),
                ("engineconfiguration", br#"{}"#.as_slice()),
                ("enginewatchdata", br#"{"nodes":[]}"#.as_slice()),
                ("ROM", b"first"),
                ("nested/rom", b"second"),
            ]),
        )
        .unwrap();

        let error = load_engine(&path).unwrap_err().to_string();
        assert!(error.contains("ambiguous"), "{error}");
        assert!(error.contains("ROM"), "{error}");
        assert!(error.contains("nested/rom"), "{error}");
    }

    #[test]
    fn zip_engine_loader_decompresses_gzip_rom_binary_payloads() {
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

        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("engine.zip");
        fs::write(
            &path,
            engine_archive_with_rom("nested\\ROM", &compressed_rom),
        )
        .unwrap();

        let package = load_engine(&path).unwrap();
        assert_eq!(package.rom, expected);
        let decoded = package
            .rom
            .chunks_exact(4)
            .map(|bytes| f32::from_le_bytes(bytes.try_into().unwrap()))
            .collect::<Vec<_>>();
        assert_eq!(decoded[0], values[0]);
        assert!(decoded[1].is_infinite() && decoded[1].is_sign_positive());
        assert!(decoded[2].is_infinite() && decoded[2].is_sign_negative());
    }

    #[test]
    fn extracted_engine_loader_matches_case_insensitive_names() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(
            temp.path().join("ENGINE.JSON"),
            br#"{"skin_name":"default-skin"}"#,
        )
        .unwrap();
        fs::write(temp.path().join("engineconfiguration"), b"{}").unwrap();
        fs::write(temp.path().join("enginewatchdata"), br#"{"nodes":[]}"#).unwrap();
        fs::write(temp.path().join("ROM"), b"rom-payload").unwrap();

        let package = load_engine(temp.path()).unwrap();
        assert_eq!(package.rom, b"rom-payload");
    }
}

#[cfg(test)]
mod next_sekai_identity_tests {
    use super::{
        load_background_assets, load_cached_skin_assets, load_effect_assets, load_engine,
        load_particle_assets, load_skin_assets, EngineMetadata, NEXT_SEKAI_SKIN_NAME,
    };
    use std::path::PathBuf;

    #[test]
    fn official_nse_identity_is_detected_from_upstream_metadata() {
        let metadata: EngineMetadata = serde_json::from_str(
            r###"{"name":"next-sekai","version":13,"title":{"en":"##LOCALIZE:{\"en\":\"Next SEKAI\"}"},"description":{"en":"https://github.com/Next-SEKAI/sonolus-next-sekai-engine"}}"###,
        )
        .unwrap();
        assert!(metadata.is_next_sekai());
    }

    #[test]
    fn unrelated_format_thirteen_engine_is_not_detected_as_nse() {
        let metadata: EngineMetadata = serde_json::from_str(
            r#"{"version":13,"title":{"en":"Another Engine"},"description":{"en":"A Sekai-inspired engine"}}"#,
        )
        .unwrap();
        assert!(!metadata.is_next_sekai());
    }

    #[test]
    fn same_engine_name_with_another_sonolus_format_is_not_detected_as_nse() {
        let metadata: EngineMetadata = serde_json::from_str(
            r#"{"version":12,"name":"next-sekai","title":{"en":"Next SEKAI"}}"#,
        )
        .unwrap();
        assert!(!metadata.is_next_sekai());
    }

    #[test]
    fn pinned_nse_engine_and_skin_archives_load() {
        let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let engine = load_engine(&repository.join("assets/nse/next-sekai-engine.zip")).unwrap();
        assert_eq!(engine.metadata.version, Some(13));
        assert!(engine.metadata.is_next_sekai());
        assert_eq!(
            engine.metadata.resource_defaults()[0],
            ("skins".to_owned(), NEXT_SEKAI_SKIN_NAME.to_owned())
        );

        let skin = load_skin_assets(
            &repository.join("web/static/nse/next-sekai-skin.scp"),
            NEXT_SEKAI_SKIN_NAME,
        )
        .unwrap();
        assert!(!skin.sprites.is_empty());
        assert!(skin.width > 0 && skin.height > 0);
        assert_eq!(skin.rgba.len(), (skin.width * skin.height * 4) as usize);

        let defaults_path = repository.join("assets/nse/next-sekai-defaults.scp");
        let effects = load_effect_assets(&defaults_path, NEXT_SEKAI_SKIN_NAME).unwrap();
        assert!(!effects.clips.is_empty());
        assert!(effects.clips.values().any(Option::is_some));
        let particles = load_particle_assets(&defaults_path, NEXT_SEKAI_SKIN_NAME).unwrap();
        assert!(!particles.effects.is_empty());
        let background = load_background_assets(&defaults_path, NEXT_SEKAI_SKIN_NAME).unwrap();
        assert!(background.width > 0 && background.height > 0);
    }

    #[test]
    fn native_skin_cache_reuses_prepared_atlas_across_frame_sessions() {
        let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let skin_path = repository.join("assets/nse/next-sekai-skin.scp");
        let first = load_cached_skin_assets(&skin_path, NEXT_SEKAI_SKIN_NAME).unwrap();
        let second = load_cached_skin_assets(&skin_path, NEXT_SEKAI_SKIN_NAME).unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &second));
    }
}

#[cfg(test)]
mod level_detection_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn level_format_follows_the_content_not_the_file_name() {
        let root = std::env::temp_dir().join(format!("sono-level-sniff-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let json = br#"{"bgmOffset":1.5,"entities":[]}"#;

        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        gzip.write_all(json).unwrap();
        let gzip_as_zip = root.join("gzip.zip");
        fs::write(&gzip_as_zip, gzip.finish().unwrap()).unwrap();
        let json_as_zip = root.join("plain.zip");
        fs::write(&json_as_zip, json).unwrap();
        let package = root.join("package.nsld");
        let mut zip = zip::ZipWriter::new(fs::File::create(&package).unwrap());
        zip.start_file("level.data", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(json).unwrap();
        zip.finish().unwrap();

        let results: Vec<_> = [gzip_as_zip, json_as_zip, package]
            .iter()
            .map(|path| (load_level(path), load_level_bounded(path, 4096)))
            .collect();
        fs::remove_dir_all(&root).unwrap();
        for (ordinary, bounded) in results {
            assert_eq!(ordinary.unwrap().bgm_offset, Some(1.5));
            assert_eq!(bounded.unwrap().bgm_offset, Some(1.5));
        }
    }
}
