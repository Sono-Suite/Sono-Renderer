//! Desktop in-app updater and active-bundle resolver for Next SEKAI Engine (NSE)
//! and the official Next SEKAI Skin (NxSk).
//!
//! Downloaded updates are verified and written atomically to
//! `store_paths::user_data_root().join("nse")`. On-disk `assets/nse/` files
//! beside the executable are never modified. When neither a verified update
//! cache nor an on-disk `assets/nse/` directory exists, pinned embedded bytes
//! compiled into the binary are extracted atomically to
//! `store_paths::user_data_root().join("nse/embedded")`.

use crate::content_hash::{sha256_file, sha256_hex};
use crate::store_paths::{application_resource_root, user_data_root};
use anyhow::{bail, Context, Result};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub const NSE_NPM_PACKAGE: &str = "@next-sekai/sonolus-next-sekai-engine";
pub const NSE_NPM_LATEST_URL: &str =
    "https://registry.npmjs.org/@next-sekai/sonolus-next-sekai-engine/latest";
pub const NSE_ENGINE_FORMAT_VERSION: u64 = 13;
pub const NSE_OFFICIAL_ENGINE_ITEM: &str = "coconut-next-sekai-1";
pub const NSE_OFFICIAL_SERVER: &str = "https://coconut.sonolus.com/next-sekai";
pub const NSE_SKIN_NAME: &str = "coconut-next-sekai-1";
pub const NSE_SKIN_API_URL: &str =
    "https://coconut.sonolus.com/next-sekai/sonolus/skins/coconut-next-sekai-1";

pub const NSE_ENGINE_ZIP_FILENAME: &str = "next-sekai-engine.zip";
pub const NSE_ENGINE_MANIFEST_FILENAME: &str = "next-sekai-engine-manifest.json";
pub const BUNDLED_ENGINE_MANIFEST_FILENAME: &str = "manifest.json";
pub const NSE_SKIN_SCP_FILENAME: &str = "next-sekai-skin.scp";
pub const NSE_SKIN_MANIFEST_FILENAME: &str = "next-sekai-skin-manifest.json";
pub const NSE_DEFAULTS_SCP_FILENAME: &str = "next-sekai-defaults.scp";
pub const NSE_DEFAULTS_MANIFEST_FILENAME: &str = "next-sekai-defaults-manifest.json";

const EMBEDDED_NSE_ENGINE_ZIP: &[u8] = include_bytes!("../assets/nse/next-sekai-engine.zip");
const EMBEDDED_NSE_ENGINE_MANIFEST: &[u8] = include_bytes!("../assets/nse/manifest.json");
const EMBEDDED_NSE_SKIN_SCP: &[u8] = include_bytes!("../assets/nse/next-sekai-skin.scp");
const EMBEDDED_NSE_SKIN_MANIFEST: &[u8] =
    include_bytes!("../assets/nse/next-sekai-skin-manifest.json");
const EMBEDDED_NSE_DEFAULTS_SCP: &[u8] = include_bytes!("../assets/nse/next-sekai-defaults.scp");
const EMBEDDED_NSE_DEFAULTS_MANIFEST: &[u8] =
    include_bytes!("../assets/nse/next-sekai-defaults-manifest.json");

const MAX_JSON_BYTES: u64 = 2 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TAR_BYTES: u64 = 128 * 1024 * 1024;
const MAX_TAR_ENTRY_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NseAssetSource {
    UpdatedCache,
    Bundled,
    Embedded,
    Missing,
}

impl NseAssetSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UpdatedCache => "updated-cache",
            Self::Bundled => "bundled",
            Self::Embedded => "embedded",
            Self::Missing => "missing",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NseEngineStatus {
    pub source: NseAssetSource,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub archive_sha256: Option<String>,
    pub archive_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NseSkinHashes {
    pub data: String,
    pub texture: String,
    pub thumbnail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NseSkinStatus {
    pub source: NseAssetSource,
    pub path: Option<PathBuf>,
    pub name: Option<String>,
    pub version: Option<u64>,
    pub archive_sha256: Option<String>,
    pub archive_bytes: Option<u64>,
    pub hashes: Option<NseSkinHashes>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NseDefaultsItemStatus {
    pub kind: String,
    pub name: String,
    pub version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NseDefaultsStatus {
    pub source: NseAssetSource,
    pub path: Option<PathBuf>,
    pub items: Vec<NseDefaultsItemStatus>,
    pub archive_sha256: Option<String>,
    pub archive_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalNseStatus {
    pub cache_dir: PathBuf,
    pub engine: NseEngineStatus,
    pub skin: NseSkinStatus,
    pub defaults: NseDefaultsStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NseEngineUpdateCheck {
    pub local_version: Option<String>,
    pub remote_version: String,
    pub update_available: bool,
    pub tarball_url: String,
    pub shasum_sha1: Option<String>,
    pub integrity: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NseSkinUpdateCheck {
    pub local_version: Option<u64>,
    pub remote_version: u64,
    pub hashes_match: bool,
    pub update_available: bool,
    pub remote_hashes: NseSkinHashes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NseUpdateCheck {
    pub engine: NseEngineUpdateCheck,
    pub skin: NseSkinUpdateCheck,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NseEngineUpdateResult {
    pub version: String,
    pub path: PathBuf,
    pub archive_sha256: String,
    pub archive_bytes: u64,
    pub updated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NseSkinUpdateResult {
    pub name: String,
    pub version: u64,
    pub path: PathBuf,
    pub archive_sha256: String,
    pub archive_bytes: u64,
    pub updated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EngineManifest {
    schema_version: u64,
    #[serde(default)]
    engine: String,
    engine_npm_package: String,
    engine_npm_version: String,
    sonolus_engine_format_version: u64,
    #[serde(default)]
    official_engine_item: String,
    #[serde(default)]
    official_server: String,
    archive_sha256: String,
    archive_bytes: u64,
    #[serde(default)]
    tarball_sha256: Option<String>,
    #[serde(default)]
    tarball_shasum_sha1: Option<String>,
    #[serde(default)]
    members: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SkinManifest {
    schema_version: u64,
    #[serde(default)]
    skin: String,
    official_item: SkinOfficialItem,
    #[serde(default)]
    source: String,
    #[serde(default)]
    server: String,
    upstream_content_sha1: NseSkinHashes,
    archive_sha256: String,
    archive_bytes: u64,
    #[serde(default)]
    contents: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SkinOfficialItem {
    name: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    subtitle: String,
    #[serde(default)]
    author: String,
    version: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DefaultsManifest {
    schema_version: u64,
    #[serde(default)]
    bundle: String,
    official_items: Vec<DefaultsOfficialItem>,
    #[serde(default)]
    server: String,
    archive_sha256: String,
    archive_bytes: u64,
    #[serde(default)]
    contents: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DefaultsOfficialItem {
    kind: String,
    name: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    subtitle: String,
    #[serde(default)]
    author: String,
    version: u64,
    #[serde(default)]
    source: String,
}

/// Directory for verified, user-local NSE & Next Sekai Skin updates.
pub fn nse_cache_dir() -> PathBuf {
    user_data_root().join("nse")
}

/// Directory where embedded NSE & Next Sekai Skin bytes are extracted on demand.
pub fn embedded_nse_dir() -> PathBuf {
    nse_cache_dir().join("embedded")
}

/// Locate the immutable bundled `assets/nse` directory if present.
pub fn bundled_nse_dir() -> Option<PathBuf> {
    let app_candidate = application_resource_root().join("assets").join("nse");
    if app_candidate.is_dir() {
        return Some(app_candidate);
    }
    let executable = std::env::current_exe().ok()?;
    executable
        .parent()?
        .ancestors()
        .map(|directory| directory.join("assets").join("nse"))
        .find(|path| path.is_dir())
}

/// Return true when `path` refers to the renderer's bundled, cached, or
/// embedded official Next SEKAI skin-only archive (which is paired with
/// `next-sekai-defaults.scp` for effects, particles, and background packages).
pub fn is_active_nse_skin_path(path: &Path) -> bool {
    if path.file_name().and_then(|name| name.to_str()) != Some(NSE_SKIN_SCP_FILENAME) {
        return false;
    }
    let candidate = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut roots = vec![nse_cache_dir(), embedded_nse_dir()];
    if let Some(bundled) = bundled_nse_dir() {
        roots.push(bundled);
    }
    roots.into_iter().any(|root| {
        let root_file = root.join(NSE_SKIN_SCP_FILENAME);
        let root_resolved = fs::canonicalize(&root_file).unwrap_or(root_file);
        candidate == root_resolved
    })
}

/// Resolve the active Next SEKAI Engine ZIP:
/// 1. Verified updated cache in `user_data_root()/nse/` (when >= fallback version)
/// 2. On-disk `assets/nse/` next to the executable
/// 3. Embedded bytes extracted atomically to `user_data_root()/nse/embedded/`
pub fn resolve_active_nse_engine_path() -> Option<PathBuf> {
    let cache_dir = nse_cache_dir();
    let bundled_dir = bundled_nse_dir();
    let embedded_dir = embedded_nse_dir();
    resolve_active_engine_with_embedded(&cache_dir, bundled_dir.as_deref(), &embedded_dir).path
}

/// Resolve the active Next SEKAI Skin SCP:
/// 1. Verified updated cache in `user_data_root()/nse/` (when >= fallback version)
/// 2. On-disk `assets/nse/` next to the executable
/// 3. Embedded bytes extracted atomically to `user_data_root()/nse/embedded/`
pub fn resolve_active_nse_skin_path() -> Option<PathBuf> {
    let cache_dir = nse_cache_dir();
    let bundled_dir = bundled_nse_dir();
    let embedded_dir = embedded_nse_dir();
    resolve_active_skin_with_embedded(&cache_dir, bundled_dir.as_deref(), &embedded_dir).path
}

/// Resolve the active Next SEKAI Defaults SCP (`effects`, `particles`, `backgrounds`):
/// 1. Verified updated cache in `user_data_root()/nse/` (when >= fallback versions)
/// 2. On-disk `assets/nse/` next to the executable
/// 3. Embedded bytes extracted atomically to `user_data_root()/nse/embedded/`
pub fn resolve_active_nse_defaults_path() -> Option<PathBuf> {
    let cache_dir = nse_cache_dir();
    let bundled_dir = bundled_nse_dir();
    let embedded_dir = embedded_nse_dir();
    resolve_active_defaults_with_embedded(&cache_dir, bundled_dir.as_deref(), &embedded_dir).path
}

/// Inspect active local NSE engine, skin, and defaults status without making any network calls.
pub fn read_local_nse_status() -> LocalNseStatus {
    let cache_dir = nse_cache_dir();
    let bundled_dir = bundled_nse_dir();
    let embedded_dir = embedded_nse_dir();
    LocalNseStatus {
        engine: resolve_active_engine_with_embedded(
            &cache_dir,
            bundled_dir.as_deref(),
            &embedded_dir,
        ),
        skin: resolve_active_skin_with_embedded(&cache_dir, bundled_dir.as_deref(), &embedded_dir),
        defaults: resolve_active_defaults_with_embedded(
            &cache_dir,
            bundled_dir.as_deref(),
            &embedded_dir,
        ),
        cache_dir,
    }
}

#[cfg(test)]
fn read_local_nse_status_in(cache_dir: &Path, bundled_dir: Option<&Path>) -> LocalNseStatus {
    LocalNseStatus {
        cache_dir: cache_dir.to_path_buf(),
        engine: resolve_active_engine_in(cache_dir, bundled_dir),
        skin: resolve_active_skin_in(cache_dir, bundled_dir),
        defaults: resolve_active_defaults_in(cache_dir, bundled_dir),
    }
}

fn embedded_engine_manifest() -> Option<EngineManifest> {
    let manifest: EngineManifest = serde_json::from_slice(EMBEDDED_NSE_ENGINE_MANIFEST).ok()?;
    if manifest.engine_npm_package != NSE_NPM_PACKAGE
        || manifest.sonolus_engine_format_version != NSE_ENGINE_FORMAT_VERSION
        || EMBEDDED_NSE_ENGINE_ZIP.len() as u64 != manifest.archive_bytes
    {
        return None;
    }
    Some(manifest)
}

fn embedded_skin_manifest() -> Option<SkinManifest> {
    let manifest: SkinManifest = serde_json::from_slice(EMBEDDED_NSE_SKIN_MANIFEST).ok()?;
    if manifest.official_item.name != NSE_SKIN_NAME
        || EMBEDDED_NSE_SKIN_SCP.len() as u64 != manifest.archive_bytes
    {
        return None;
    }
    Some(manifest)
}

fn embedded_defaults_manifest() -> Option<DefaultsManifest> {
    let manifest: DefaultsManifest = serde_json::from_slice(EMBEDDED_NSE_DEFAULTS_MANIFEST).ok()?;
    if !defaults_manifest_has_required_kinds(&manifest)
        || EMBEDDED_NSE_DEFAULTS_SCP.len() as u64 != manifest.archive_bytes
    {
        return None;
    }
    Some(manifest)
}

fn defaults_manifest_has_required_kinds(manifest: &DefaultsManifest) -> bool {
    const REQUIRED: &[&str] = &["effects", "particles", "backgrounds"];
    REQUIRED.iter().all(|kind| {
        manifest
            .official_items
            .iter()
            .any(|item| item.kind == *kind && item.name == NSE_OFFICIAL_ENGINE_ITEM)
    })
}

fn defaults_items_status(manifest: &DefaultsManifest) -> Vec<NseDefaultsItemStatus> {
    manifest
        .official_items
        .iter()
        .map(|item| NseDefaultsItemStatus {
            kind: item.kind.clone(),
            name: item.name.clone(),
            version: item.version,
        })
        .collect()
}

fn defaults_versions_at_least(
    candidate: &[NseDefaultsItemStatus],
    baseline: &[DefaultsOfficialItem],
) -> bool {
    baseline.iter().all(|base| {
        candidate
            .iter()
            .find(|item| item.kind == base.kind && item.name == base.name)
            .is_some_and(|item| item.version >= base.version)
    })
}

fn defaults_status_versions_at_least(
    candidate: &[NseDefaultsItemStatus],
    baseline: &[NseDefaultsItemStatus],
) -> bool {
    baseline.iter().all(|base| {
        candidate
            .iter()
            .find(|item| item.kind == base.kind && item.name == base.name)
            .is_some_and(|item| item.version >= base.version)
    })
}

/// `sha256_file` for the archive lookups, which the desktop UI repeats every frame.
/// A file is hashed again only when its size or modification time changes. A file written in
/// the last few seconds is not remembered: coarse file times could hide a second write.
fn cached_sha256_file(path: &Path) -> Result<(String, u64)> {
    type Stamp = (u64, std::time::SystemTime);
    static HASHES: std::sync::Mutex<BTreeMap<PathBuf, (Stamp, String)>> =
        std::sync::Mutex::new(BTreeMap::new());
    let metadata = fs::metadata(path)?;
    let stamp = (metadata.len(), metadata.modified()?);
    if let Ok(hashes) = HASHES.lock() {
        if let Some((known, sha)) = hashes.get(path) {
            if *known == stamp {
                return Ok((sha.clone(), stamp.0));
            }
        }
    }
    let (sha, len) = sha256_file(path)?;
    if let Ok(mut hashes) = HASHES.lock() {
        let settled = stamp.1.elapsed().is_ok_and(|age| age.as_secs() >= 3);
        if len == stamp.0 && settled {
            hashes.insert(path.to_path_buf(), (stamp, sha.clone()));
        }
    }
    Ok((sha, len))
}

fn ensure_embedded_file(
    dir: &Path,
    archive_name: &str,
    manifest_name: &str,
    archive_bytes: &[u8],
    manifest_bytes: &[u8],
    expected_sha256: &str,
    expected_bytes: u64,
) -> Option<PathBuf> {
    let archive_path = dir.join(archive_name);
    let manifest_path = dir.join(manifest_name);
    let already_valid = archive_path.is_file()
        && manifest_path.is_file()
        && cached_sha256_file(&archive_path)
            .ok()
            .is_some_and(|(sha, len)| {
                len == expected_bytes && sha.eq_ignore_ascii_case(expected_sha256)
            })
        && fs::read(&manifest_path)
            .ok()
            .is_some_and(|existing| existing == manifest_bytes);
    if already_valid {
        return Some(archive_path);
    }
    fs::create_dir_all(dir).ok()?;
    atomic_write(&archive_path, archive_bytes).ok()?;
    atomic_write(&manifest_path, manifest_bytes).ok()?;
    Some(archive_path)
}

fn resolve_active_engine_with_embedded(
    cache_dir: &Path,
    bundled_dir: Option<&Path>,
    embedded_dir: &Path,
) -> NseEngineStatus {
    let existing = resolve_active_engine_in(cache_dir, bundled_dir);
    let Some(embedded_manifest) = embedded_engine_manifest() else {
        return existing;
    };
    match existing.source {
        NseAssetSource::UpdatedCache => {
            let prefer_cache = existing
                .version
                .as_deref()
                .and_then(|v| compare_semver(v, &embedded_manifest.engine_npm_version))
                .map(|ord| ord != Ordering::Less)
                .unwrap_or(false);
            if prefer_cache {
                return existing;
            }
        }
        NseAssetSource::Bundled | NseAssetSource::Embedded => return existing,
        NseAssetSource::Missing => {}
    }
    if let Some(path) = ensure_embedded_file(
        embedded_dir,
        NSE_ENGINE_ZIP_FILENAME,
        BUNDLED_ENGINE_MANIFEST_FILENAME,
        EMBEDDED_NSE_ENGINE_ZIP,
        EMBEDDED_NSE_ENGINE_MANIFEST,
        &embedded_manifest.archive_sha256,
        embedded_manifest.archive_bytes,
    ) {
        NseEngineStatus {
            source: NseAssetSource::Embedded,
            path: Some(path),
            version: Some(embedded_manifest.engine_npm_version),
            archive_sha256: Some(embedded_manifest.archive_sha256),
            archive_bytes: Some(embedded_manifest.archive_bytes),
        }
    } else {
        existing
    }
}

fn resolve_active_skin_with_embedded(
    cache_dir: &Path,
    bundled_dir: Option<&Path>,
    embedded_dir: &Path,
) -> NseSkinStatus {
    let existing = resolve_active_skin_in(cache_dir, bundled_dir);
    let Some(embedded_manifest) = embedded_skin_manifest() else {
        return existing;
    };
    match existing.source {
        NseAssetSource::UpdatedCache => {
            if existing
                .version
                .is_some_and(|v| v >= embedded_manifest.official_item.version)
            {
                return existing;
            }
        }
        NseAssetSource::Bundled | NseAssetSource::Embedded => return existing,
        NseAssetSource::Missing => {}
    }
    if let Some(path) = ensure_embedded_file(
        embedded_dir,
        NSE_SKIN_SCP_FILENAME,
        NSE_SKIN_MANIFEST_FILENAME,
        EMBEDDED_NSE_SKIN_SCP,
        EMBEDDED_NSE_SKIN_MANIFEST,
        &embedded_manifest.archive_sha256,
        embedded_manifest.archive_bytes,
    ) {
        NseSkinStatus {
            source: NseAssetSource::Embedded,
            path: Some(path),
            name: Some(embedded_manifest.official_item.name),
            version: Some(embedded_manifest.official_item.version),
            archive_sha256: Some(embedded_manifest.archive_sha256),
            archive_bytes: Some(embedded_manifest.archive_bytes),
            hashes: Some(embedded_manifest.upstream_content_sha1),
        }
    } else {
        existing
    }
}

fn resolve_active_defaults_with_embedded(
    cache_dir: &Path,
    bundled_dir: Option<&Path>,
    embedded_dir: &Path,
) -> NseDefaultsStatus {
    let existing = resolve_active_defaults_in(cache_dir, bundled_dir);
    let Some(embedded_manifest) = embedded_defaults_manifest() else {
        return existing;
    };
    match existing.source {
        NseAssetSource::UpdatedCache => {
            if defaults_versions_at_least(&existing.items, &embedded_manifest.official_items) {
                return existing;
            }
        }
        NseAssetSource::Bundled | NseAssetSource::Embedded => return existing,
        NseAssetSource::Missing => {}
    }
    if let Some(path) = ensure_embedded_file(
        embedded_dir,
        NSE_DEFAULTS_SCP_FILENAME,
        NSE_DEFAULTS_MANIFEST_FILENAME,
        EMBEDDED_NSE_DEFAULTS_SCP,
        EMBEDDED_NSE_DEFAULTS_MANIFEST,
        &embedded_manifest.archive_sha256,
        embedded_manifest.archive_bytes,
    ) {
        NseDefaultsStatus {
            source: NseAssetSource::Embedded,
            path: Some(path),
            items: defaults_items_status(&embedded_manifest),
            archive_sha256: Some(embedded_manifest.archive_sha256),
            archive_bytes: Some(embedded_manifest.archive_bytes),
        }
    } else {
        existing
    }
}

fn validate_engine_candidate(
    archive_path: &Path,
    manifest_path: &Path,
) -> Option<(EngineManifest, PathBuf)> {
    if !archive_path.is_file() || !manifest_path.is_file() {
        return None;
    }
    let text = fs::read_to_string(manifest_path).ok()?;
    let manifest: EngineManifest = serde_json::from_str(&text).ok()?;
    if manifest.engine_npm_package != NSE_NPM_PACKAGE
        || manifest.sonolus_engine_format_version != NSE_ENGINE_FORMAT_VERSION
    {
        return None;
    }
    let (sha256, bytes) = cached_sha256_file(archive_path).ok()?;
    if bytes != manifest.archive_bytes || !sha256.eq_ignore_ascii_case(&manifest.archive_sha256) {
        return None;
    }
    Some((manifest, archive_path.to_path_buf()))
}

fn validate_skin_candidate(
    archive_path: &Path,
    manifest_path: &Path,
) -> Option<(SkinManifest, PathBuf)> {
    if !archive_path.is_file() || !manifest_path.is_file() {
        return None;
    }
    let text = fs::read_to_string(manifest_path).ok()?;
    let manifest: SkinManifest = serde_json::from_str(&text).ok()?;
    if manifest.official_item.name != NSE_SKIN_NAME {
        return None;
    }
    let (sha256, bytes) = cached_sha256_file(archive_path).ok()?;
    if bytes != manifest.archive_bytes || !sha256.eq_ignore_ascii_case(&manifest.archive_sha256) {
        return None;
    }
    Some((manifest, archive_path.to_path_buf()))
}

fn validate_defaults_candidate(
    archive_path: &Path,
    manifest_path: &Path,
) -> Option<(DefaultsManifest, PathBuf)> {
    if !archive_path.is_file() || !manifest_path.is_file() {
        return None;
    }
    let text = fs::read_to_string(manifest_path).ok()?;
    let manifest: DefaultsManifest = serde_json::from_str(&text).ok()?;
    if !defaults_manifest_has_required_kinds(&manifest) {
        return None;
    }
    let (sha256, bytes) = cached_sha256_file(archive_path).ok()?;
    if bytes != manifest.archive_bytes || !sha256.eq_ignore_ascii_case(&manifest.archive_sha256) {
        return None;
    }
    Some((manifest, archive_path.to_path_buf()))
}

fn resolve_active_engine_in(cache_dir: &Path, bundled_dir: Option<&Path>) -> NseEngineStatus {
    let cached = validate_engine_candidate(
        &cache_dir.join(NSE_ENGINE_ZIP_FILENAME),
        &cache_dir.join(NSE_ENGINE_MANIFEST_FILENAME),
    );
    let bundled = bundled_dir.and_then(|dir| {
        validate_engine_candidate(
            &dir.join(NSE_ENGINE_ZIP_FILENAME),
            &dir.join(BUNDLED_ENGINE_MANIFEST_FILENAME),
        )
        .or_else(|| {
            validate_engine_candidate(
                &dir.join(NSE_ENGINE_ZIP_FILENAME),
                &dir.join(NSE_ENGINE_MANIFEST_FILENAME),
            )
        })
    });

    match (cached, bundled) {
        (Some((c, c_path)), Some((b, b_path))) => {
            let prefer_cache = compare_semver(&c.engine_npm_version, &b.engine_npm_version)
                .map(|ord| ord != Ordering::Less)
                .unwrap_or(false);
            if prefer_cache {
                NseEngineStatus {
                    source: NseAssetSource::UpdatedCache,
                    path: Some(c_path),
                    version: Some(c.engine_npm_version),
                    archive_sha256: Some(c.archive_sha256),
                    archive_bytes: Some(c.archive_bytes),
                }
            } else {
                NseEngineStatus {
                    source: NseAssetSource::Bundled,
                    path: Some(b_path),
                    version: Some(b.engine_npm_version),
                    archive_sha256: Some(b.archive_sha256),
                    archive_bytes: Some(b.archive_bytes),
                }
            }
        }
        (Some((c, c_path)), None) => NseEngineStatus {
            source: NseAssetSource::UpdatedCache,
            path: Some(c_path),
            version: Some(c.engine_npm_version),
            archive_sha256: Some(c.archive_sha256),
            archive_bytes: Some(c.archive_bytes),
        },
        (None, Some((b, b_path))) => NseEngineStatus {
            source: NseAssetSource::Bundled,
            path: Some(b_path),
            version: Some(b.engine_npm_version),
            archive_sha256: Some(b.archive_sha256),
            archive_bytes: Some(b.archive_bytes),
        },
        (None, None) => {
            // Last-resort unmanifested bundled archive if present.
            if let Some(path) = bundled_dir
                .map(|dir| dir.join(NSE_ENGINE_ZIP_FILENAME))
                .filter(|p| p.is_file())
            {
                let (sha256, bytes) = cached_sha256_file(&path).ok().unzip();
                NseEngineStatus {
                    source: NseAssetSource::Bundled,
                    path: Some(path),
                    version: None,
                    archive_sha256: sha256,
                    archive_bytes: bytes,
                }
            } else {
                NseEngineStatus {
                    source: NseAssetSource::Missing,
                    path: None,
                    version: None,
                    archive_sha256: None,
                    archive_bytes: None,
                }
            }
        }
    }
}

fn resolve_active_skin_in(cache_dir: &Path, bundled_dir: Option<&Path>) -> NseSkinStatus {
    let cached = validate_skin_candidate(
        &cache_dir.join(NSE_SKIN_SCP_FILENAME),
        &cache_dir.join(NSE_SKIN_MANIFEST_FILENAME),
    );
    let bundled = bundled_dir.and_then(|dir| {
        validate_skin_candidate(
            &dir.join(NSE_SKIN_SCP_FILENAME),
            &dir.join(NSE_SKIN_MANIFEST_FILENAME),
        )
    });

    match (cached, bundled) {
        (Some((c, c_path)), Some((b, b_path))) => {
            if c.official_item.version >= b.official_item.version {
                NseSkinStatus {
                    source: NseAssetSource::UpdatedCache,
                    path: Some(c_path),
                    name: Some(c.official_item.name),
                    version: Some(c.official_item.version),
                    archive_sha256: Some(c.archive_sha256),
                    archive_bytes: Some(c.archive_bytes),
                    hashes: Some(c.upstream_content_sha1),
                }
            } else {
                NseSkinStatus {
                    source: NseAssetSource::Bundled,
                    path: Some(b_path),
                    name: Some(b.official_item.name),
                    version: Some(b.official_item.version),
                    archive_sha256: Some(b.archive_sha256),
                    archive_bytes: Some(b.archive_bytes),
                    hashes: Some(b.upstream_content_sha1),
                }
            }
        }
        (Some((c, c_path)), None) => NseSkinStatus {
            source: NseAssetSource::UpdatedCache,
            path: Some(c_path),
            name: Some(c.official_item.name),
            version: Some(c.official_item.version),
            archive_sha256: Some(c.archive_sha256),
            archive_bytes: Some(c.archive_bytes),
            hashes: Some(c.upstream_content_sha1),
        },
        (None, Some((b, b_path))) => NseSkinStatus {
            source: NseAssetSource::Bundled,
            path: Some(b_path),
            name: Some(b.official_item.name),
            version: Some(b.official_item.version),
            archive_sha256: Some(b.archive_sha256),
            archive_bytes: Some(b.archive_bytes),
            hashes: Some(b.upstream_content_sha1),
        },
        (None, None) => {
            if let Some(path) = bundled_dir
                .map(|dir| dir.join(NSE_SKIN_SCP_FILENAME))
                .filter(|p| p.is_file())
            {
                let (sha256, bytes) = cached_sha256_file(&path).ok().unzip();
                NseSkinStatus {
                    source: NseAssetSource::Bundled,
                    path: Some(path),
                    name: Some(NSE_SKIN_NAME.to_owned()),
                    version: None,
                    archive_sha256: sha256,
                    archive_bytes: bytes,
                    hashes: None,
                }
            } else {
                NseSkinStatus {
                    source: NseAssetSource::Missing,
                    path: None,
                    name: None,
                    version: None,
                    archive_sha256: None,
                    archive_bytes: None,
                    hashes: None,
                }
            }
        }
    }
}

fn resolve_active_defaults_in(cache_dir: &Path, bundled_dir: Option<&Path>) -> NseDefaultsStatus {
    let cached = validate_defaults_candidate(
        &cache_dir.join(NSE_DEFAULTS_SCP_FILENAME),
        &cache_dir.join(NSE_DEFAULTS_MANIFEST_FILENAME),
    );
    let bundled = bundled_dir.and_then(|dir| {
        validate_defaults_candidate(
            &dir.join(NSE_DEFAULTS_SCP_FILENAME),
            &dir.join(NSE_DEFAULTS_MANIFEST_FILENAME),
        )
    });

    match (cached, bundled) {
        (Some((c, c_path)), Some((b, b_path))) => {
            let c_items = defaults_items_status(&c);
            let b_items = defaults_items_status(&b);
            if defaults_status_versions_at_least(&c_items, &b_items) {
                NseDefaultsStatus {
                    source: NseAssetSource::UpdatedCache,
                    path: Some(c_path),
                    items: c_items,
                    archive_sha256: Some(c.archive_sha256),
                    archive_bytes: Some(c.archive_bytes),
                }
            } else {
                NseDefaultsStatus {
                    source: NseAssetSource::Bundled,
                    path: Some(b_path),
                    items: b_items,
                    archive_sha256: Some(b.archive_sha256),
                    archive_bytes: Some(b.archive_bytes),
                }
            }
        }
        (Some((c, c_path)), None) => NseDefaultsStatus {
            source: NseAssetSource::UpdatedCache,
            path: Some(c_path),
            items: defaults_items_status(&c),
            archive_sha256: Some(c.archive_sha256),
            archive_bytes: Some(c.archive_bytes),
        },
        (None, Some((b, b_path))) => NseDefaultsStatus {
            source: NseAssetSource::Bundled,
            path: Some(b_path),
            items: defaults_items_status(&b),
            archive_sha256: Some(b.archive_sha256),
            archive_bytes: Some(b.archive_bytes),
        },
        (None, None) => {
            if let Some(path) = bundled_dir
                .map(|dir| dir.join(NSE_DEFAULTS_SCP_FILENAME))
                .filter(|p| p.is_file())
            {
                let (sha256, bytes) = cached_sha256_file(&path).ok().unzip();
                NseDefaultsStatus {
                    source: NseAssetSource::Bundled,
                    path: Some(path),
                    items: Vec::new(),
                    archive_sha256: sha256,
                    archive_bytes: bytes,
                }
            } else {
                NseDefaultsStatus {
                    source: NseAssetSource::Missing,
                    path: None,
                    items: Vec::new(),
                    archive_sha256: None,
                    archive_bytes: None,
                }
            }
        }
    }
}

/// Check npm and the official Next SEKAI server for newer NSE engine or skin releases.
pub fn check_nse_updates() -> Result<NseUpdateCheck> {
    let local = read_local_nse_status();
    let engine = fetch_engine_update_check(local.engine.version.as_deref())?;
    let skin_json = fetch_json_https(NSE_SKIN_API_URL)?;
    let skin = evaluate_skin_update_check(&local.skin, &skin_json)?;
    Ok(NseUpdateCheck { engine, skin })
}

/// Download, verify, package, and atomically install the latest NSE engine into the user cache.
pub fn update_nse_engine() -> Result<NseEngineUpdateResult> {
    let local = read_local_nse_status();
    let check = fetch_engine_update_check(local.engine.version.as_deref())?;
    if !check.update_available {
        if let (Some(path), Some(sha256), Some(bytes)) = (
            local.engine.path,
            local.engine.archive_sha256,
            local.engine.archive_bytes,
        ) {
            return Ok(NseEngineUpdateResult {
                version: check.remote_version,
                path,
                archive_sha256: sha256,
                archive_bytes: bytes,
                updated: false,
            });
        }
    }

    let tarball_bytes = fetch_bytes_https(&check.tarball_url, MAX_DOWNLOAD_BYTES)
        .with_context(|| format!("downloading NSE tarball from {}", check.tarball_url))?;
    if let Some(expected_shasum) = check.shasum_sha1.as_deref() {
        verify_sha1_hex(&tarball_bytes, expected_shasum, "NSE npm tarball")?;
    }
    let tarball_sha256 = sha256_hex(&tarball_bytes);

    let (package_version, metadata, entries) =
        extract_engine_payload_from_tar_gz(&tarball_bytes)
            .context("extracting NSE Sonolus engine payload from npm tarball")?;
    if package_version != check.remote_version {
        bail!(
            "NSE tarball package version mismatch: registry reported {}, tarball contains {}",
            check.remote_version,
            package_version
        );
    }

    let mut member_sizes = BTreeMap::new();
    let mut zip_entries: Vec<(&str, Vec<u8>)> = Vec::with_capacity(entries.len() + 1);
    let metadata_bytes = serde_json::to_vec_pretty(&metadata)
        .map(|mut bytes| {
            bytes.push(b'\n');
            bytes
        })
        .context("serializing NSE engine.json")?;
    member_sizes.insert("engine.json".to_owned(), metadata_bytes.len() as u64);
    zip_entries.push(("engine.json", metadata_bytes));

    const ORDERED_ASSETS: &[&str] = &[
        "EngineConfiguration",
        "EnginePlayData",
        "EnginePreviewData",
        "EngineRom",
        "EngineTutorialData",
        "EngineWatchData",
        "thumbnail.png",
    ];
    for name in ORDERED_ASSETS {
        let bytes = entries
            .get(*name)
            .with_context(|| format!("NSE tarball is missing required asset {name}"))?;
        member_sizes.insert((*name).to_owned(), bytes.len() as u64);
        zip_entries.push((*name, bytes.clone()));
    }

    let archive_bytes = build_zip_bytes(&zip_entries)?;
    let archive_sha256 = sha256_hex(&archive_bytes);
    let archive_len = archive_bytes.len() as u64;

    let manifest = EngineManifest {
        schema_version: 1,
        engine: "Next SEKAI".to_owned(),
        engine_npm_package: NSE_NPM_PACKAGE.to_owned(),
        engine_npm_version: package_version.clone(),
        sonolus_engine_format_version: NSE_ENGINE_FORMAT_VERSION,
        official_engine_item: NSE_OFFICIAL_ENGINE_ITEM.to_owned(),
        official_server: NSE_OFFICIAL_SERVER.to_owned(),
        archive_sha256: archive_sha256.clone(),
        archive_bytes: archive_len,
        tarball_sha256: Some(tarball_sha256),
        tarball_shasum_sha1: check.shasum_sha1,
        members: member_sizes,
    };
    let mut manifest_bytes =
        serde_json::to_vec_pretty(&manifest).context("serializing NSE engine manifest")?;
    manifest_bytes.push(b'\n');

    let cache_dir = nse_cache_dir();
    fs::create_dir_all(&cache_dir)
        .with_context(|| format!("creating NSE cache directory {}", cache_dir.display()))?;
    let target_zip = cache_dir.join(NSE_ENGINE_ZIP_FILENAME);
    let target_manifest = cache_dir.join(NSE_ENGINE_MANIFEST_FILENAME);
    atomic_write(&target_zip, &archive_bytes)?;
    atomic_write(&target_manifest, &manifest_bytes)?;

    Ok(NseEngineUpdateResult {
        version: package_version,
        path: target_zip,
        archive_sha256,
        archive_bytes: archive_len,
        updated: true,
    })
}

/// Download, SHA-1 verify all 3 blobs, package, and atomically install the official
/// Next SEKAI Skin (NxSk) into the user cache.
pub fn update_nse_skin() -> Result<NseSkinUpdateResult> {
    let local = read_local_nse_status();
    let api_json = fetch_json_https(NSE_SKIN_API_URL)?;
    let check = evaluate_skin_update_check(&local.skin, &api_json)?;
    if !check.update_available {
        if let (Some(path), Some(sha256), Some(bytes)) = (
            local.skin.path,
            local.skin.archive_sha256,
            local.skin.archive_bytes,
        ) {
            return Ok(NseSkinUpdateResult {
                name: NSE_SKIN_NAME.to_owned(),
                version: check.remote_version,
                path,
                archive_sha256: sha256,
                archive_bytes: bytes,
                updated: false,
            });
        }
    }

    let item = api_json.get("item").unwrap_or(&api_json);
    let mut normalized_item = item.clone();
    let mut archive_entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    for (role, expected_hash) in [
        ("thumbnail", &check.remote_hashes.thumbnail),
        ("data", &check.remote_hashes.data),
        ("texture", &check.remote_hashes.texture),
    ] {
        let asset_url = item
            .get(role)
            .and_then(|v| v.get("url"))
            .and_then(Value::as_str)
            .with_context(|| format!("official skin item is missing {role}.url"))?;
        let full_url = resolve_sonolus_asset_url(NSE_OFFICIAL_SERVER, asset_url)?;
        let bytes = fetch_bytes_https(&full_url, MAX_DOWNLOAD_BYTES)
            .with_context(|| format!("downloading official skin {role} from {full_url}"))?;
        verify_sha1_hex(&bytes, expected_hash, &format!("official skin {role}"))?;
        let repo_entry = format!("sonolus/repository/{expected_hash}");
        archive_entries.insert(repo_entry, bytes);
        if let Some(obj) = normalized_item.get_mut(role).and_then(Value::as_object_mut) {
            obj.insert(
                "url".to_owned(),
                Value::String(format!("/sonolus/repository/{expected_hash}")),
            );
        }
    }

    let item_name = item
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(NSE_SKIN_NAME);
    let mut item_bytes =
        serde_json::to_vec(&json!({ "item": normalized_item })).context("serializing skin item")?;
    item_bytes.push(b'\n');
    archive_entries.insert(format!("sonolus/skins/{item_name}"), item_bytes);

    let ordered_entries: Vec<(&str, Vec<u8>)> = archive_entries
        .iter()
        .map(|(k, v)| (k.as_str(), v.clone()))
        .collect();
    let archive_bytes = build_zip_bytes(&ordered_entries)?;
    let archive_sha256 = sha256_hex(&archive_bytes);
    let archive_len = archive_bytes.len() as u64;

    let manifest = SkinManifest {
        schema_version: 1,
        skin: "Next SEKAI Skin (NxSk)".to_owned(),
        official_item: SkinOfficialItem {
            name: item_name.to_owned(),
            title: item
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            subtitle: item
                .get("subtitle")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            author: item
                .get("author")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            version: check.remote_version,
        },
        source: NSE_SKIN_API_URL.to_owned(),
        server: NSE_OFFICIAL_SERVER.to_owned(),
        upstream_content_sha1: check.remote_hashes,
        archive_sha256: archive_sha256.clone(),
        archive_bytes: archive_len,
        contents: archive_entries
            .into_iter()
            .map(|(k, v)| (k, v.len() as u64))
            .collect(),
    };
    let mut manifest_bytes =
        serde_json::to_vec_pretty(&manifest).context("serializing NSE skin manifest")?;
    manifest_bytes.push(b'\n');

    let cache_dir = nse_cache_dir();
    fs::create_dir_all(&cache_dir)
        .with_context(|| format!("creating NSE cache directory {}", cache_dir.display()))?;
    let target_scp = cache_dir.join(NSE_SKIN_SCP_FILENAME);
    let target_manifest = cache_dir.join(NSE_SKIN_MANIFEST_FILENAME);
    atomic_write(&target_scp, &archive_bytes)?;
    atomic_write(&target_manifest, &manifest_bytes)?;

    Ok(NseSkinUpdateResult {
        name: item_name.to_owned(),
        version: check.remote_version,
        path: target_scp,
        archive_sha256,
        archive_bytes: archive_len,
        updated: true,
    })
}

fn fetch_engine_update_check(local_version: Option<&str>) -> Result<NseEngineUpdateCheck> {
    let json = fetch_json_https(NSE_NPM_LATEST_URL)?;
    let remote_version = json
        .get("version")
        .and_then(Value::as_str)
        .context("npm registry response is missing version")?
        .to_owned();
    let dist = json
        .get("dist")
        .context("npm registry response is missing dist metadata")?;
    let tarball_url = dist
        .get("tarball")
        .and_then(Value::as_str)
        .context("npm registry response is missing dist.tarball")?
        .to_owned();
    if !tarball_url.starts_with("https://") {
        bail!("refusing non-HTTPS NSE tarball URL: {tarball_url}");
    }
    let shasum_sha1 = dist
        .get("shasum")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let integrity = dist
        .get("integrity")
        .and_then(Value::as_str)
        .map(str::to_owned);

    let update_available = match local_version {
        Some(local) => compare_semver(&remote_version, local)
            .map(|ord| ord == Ordering::Greater)
            .unwrap_or(remote_version != local),
        None => true,
    };

    Ok(NseEngineUpdateCheck {
        local_version: local_version.map(str::to_owned),
        remote_version,
        update_available,
        tarball_url,
        shasum_sha1,
        integrity,
    })
}

fn evaluate_skin_update_check(
    local: &NseSkinStatus,
    api_json: &Value,
) -> Result<NseSkinUpdateCheck> {
    let item = api_json.get("item").unwrap_or(api_json);
    let remote_name = item
        .get("name")
        .and_then(Value::as_str)
        .context("official skin response is missing item.name")?;
    if remote_name != NSE_SKIN_NAME {
        bail!("unexpected official skin item name: expected {NSE_SKIN_NAME}, got {remote_name}");
    }
    let remote_version = item
        .get("version")
        .and_then(Value::as_u64)
        .context("official skin response is missing item.version")?;
    let remote_hashes = NseSkinHashes {
        data: item
            .get("data")
            .and_then(|v| v.get("hash"))
            .and_then(Value::as_str)
            .context("official skin response is missing data.hash")?
            .to_ascii_lowercase(),
        texture: item
            .get("texture")
            .and_then(|v| v.get("hash"))
            .and_then(Value::as_str)
            .context("official skin response is missing texture.hash")?
            .to_ascii_lowercase(),
        thumbnail: item
            .get("thumbnail")
            .and_then(|v| v.get("hash"))
            .and_then(Value::as_str)
            .context("official skin response is missing thumbnail.hash")?
            .to_ascii_lowercase(),
    };
    let hashes_match = local.hashes.as_ref() == Some(&remote_hashes);
    let update_available = local.version != Some(remote_version) || !hashes_match;
    Ok(NseSkinUpdateCheck {
        local_version: local.version,
        remote_version,
        hashes_match,
        update_available,
        remote_hashes,
    })
}

fn resolve_sonolus_asset_url(server: &str, url: &str) -> Result<String> {
    if url.starts_with("https://") {
        return Ok(url.to_owned());
    }
    if url.starts_with('/') {
        let origin = server
            .find("://")
            .and_then(|scheme_end| {
                let rest = &server[scheme_end + 3..];
                let path_start = rest.find('/').unwrap_or(rest.len());
                Some(&server[..scheme_end + 3 + path_start])
            })
            .context("invalid Sonolus server URL")?;
        return Ok(format!("{origin}{url}"));
    }
    bail!("refusing unsupported skin asset URL: {url}");
}

fn fetch_json_https(url: &str) -> Result<Value> {
    let bytes = fetch_bytes_https(url, MAX_JSON_BYTES)?;
    serde_json::from_slice(&bytes).with_context(|| format!("parsing JSON response from {url}"))
}

fn fetch_bytes_https(url: &str, max_bytes: u64) -> Result<Vec<u8>> {
    if !url.starts_with("https://") {
        bail!("refusing non-HTTPS URL: {url}");
    }
    #[cfg(any(windows, all(target_os = "linux", target_arch = "x86_64")))]
    {
        let curl = crate::media_acquisition::system_curl()?;
        let output = crate::export_control::hide_child_window(&mut Command::new(&curl))
            .args([
                "--disable",
                "--fail",
                "--location",
                "--silent",
                "--show-error",
                "--proto",
                "=https",
                "--tlsv1.2",
                "--connect-timeout",
                "15",
                "--max-time",
                "120",
                "--max-filesize",
            ])
            .arg(max_bytes.to_string())
            .arg(url)
            .output()
            .with_context(|| format!("running system curl for {url}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("HTTPS request to {url} failed: {}", stderr.trim());
        }
        if output.stdout.len() as u64 > max_bytes {
            bail!("HTTPS response from {url} exceeded {max_bytes} bytes");
        }
        Ok(output.stdout)
    }
    #[cfg(not(any(windows, all(target_os = "linux", target_arch = "x86_64"))))]
    {
        let _ = max_bytes;
        bail!("system curl updater is unavailable on this platform")
    }
}

fn verify_sha1_hex(bytes: &[u8], expected_hex: &str, label: &str) -> Result<()> {
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    let actual_hex = hex::encode(hasher.finalize());
    if !actual_hex.eq_ignore_ascii_case(expected_hex) {
        bail!("{label} SHA-1 mismatch: expected {expected_hex}, got {actual_hex}");
    }
    Ok(())
}

fn atomic_write(target: &Path, bytes: &[u8]) -> Result<()> {
    let parent = target
        .parent()
        .context("atomic write target has no parent directory")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("creating temp file in {}", parent.display()))?;
    temp.write_all(bytes)
        .with_context(|| format!("writing temp file for {}", target.display()))?;
    temp.flush()
        .with_context(|| format!("flushing temp file for {}", target.display()))?;
    temp.persist(target)
        .map_err(|err| err.error)
        .with_context(|| format!("atomically replacing {}", target.display()))?;
    Ok(())
}

fn build_zip_bytes(entries: &[(&str, Vec<u8>)]) -> Result<Vec<u8>> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in entries {
            writer
                .start_file(*name, options)
                .with_context(|| format!("starting ZIP entry {name}"))?;
            writer
                .write_all(data)
                .with_context(|| format!("writing ZIP entry {name}"))?;
        }
        writer.finish().context("finalizing ZIP archive")?;
    }
    Ok(cursor.into_inner())
}

fn extract_engine_payload_from_tar_gz(
    tar_gz: &[u8],
) -> Result<(String, Value, BTreeMap<String, Vec<u8>>)> {
    let decoder = GzDecoder::new(Cursor::new(tar_gz));
    let mut tar_bytes = Vec::new();
    decoder
        .take(MAX_TAR_BYTES + 1)
        .read_to_end(&mut tar_bytes)
        .context("decompressing gzip tarball")?;
    if tar_bytes.len() as u64 > MAX_TAR_BYTES {
        bail!("decompressed NSE tarball exceeded {MAX_TAR_BYTES} bytes");
    }

    let raw_entries = extract_tar_entries(&tar_bytes)?;
    let pkg_json_bytes = raw_entries
        .get("package/package.json")
        .context("NSE tarball is missing package/package.json")?;
    let pkg_json: Value =
        serde_json::from_slice(pkg_json_bytes).context("parsing package/package.json")?;
    let version = pkg_json
        .get("version")
        .and_then(Value::as_str)
        .context("package/package.json is missing version")?
        .to_owned();

    let exports = pkg_json.get("exports").and_then(Value::as_object);
    let resolve_export = |export_key: &str, fallback: &str| -> String {
        let rel = exports
            .and_then(|map| map.get(export_key))
            .and_then(Value::as_str)
            .unwrap_or(fallback);
        let trimmed = rel.strip_prefix("./").unwrap_or(rel);
        format!("package/{trimmed}")
    };

    let mapping = [
        (
            "EngineConfiguration",
            resolve_export("./EngineConfiguration", "./dist/EngineConfiguration"),
        ),
        (
            "EnginePlayData",
            resolve_export("./EnginePlayData", "./dist/EnginePlayData"),
        ),
        (
            "EnginePreviewData",
            resolve_export("./EnginePreviewData", "./dist/EnginePreviewData"),
        ),
        (
            "EngineRom",
            resolve_export("./EngineRom", "./dist/EngineRom"),
        ),
        (
            "EngineTutorialData",
            resolve_export("./EngineTutorialData", "./dist/EngineTutorialData"),
        ),
        (
            "EngineWatchData",
            resolve_export("./EngineWatchData", "./dist/EngineWatchData"),
        ),
        (
            "thumbnail.png",
            resolve_export("./EngineThumbnail", "./dist/thumbnail.png"),
        ),
    ];

    let mut extracted = BTreeMap::new();
    for (archive_name, tar_key) in mapping {
        let bytes = raw_entries
            .get(&tar_key)
            .with_context(|| format!("NSE tarball is missing {tar_key} for {archive_name}"))?;
        extracted.insert(archive_name.to_owned(), bytes.clone());
    }

    let metadata = json!({
        "name": "next-sekai",
        "version": NSE_ENGINE_FORMAT_VERSION,
        "title": { "en": "##LOCALIZE:{\"en\":\"Next SEKAI\"}" },
        "subtitle": { "en": "##LOCALIZE:{\"en\":\"Next SEKAI\"}" },
        "author": { "en": "qwewqa#590353" },
        "description": {
            "en": format!(
                "A new Project Sekai inspired engine for Sonolus.\nVersion: {version}\n\nGitHub Repository\nhttps://github.com/Next-SEKAI/sonolus-next-sekai-engine"
            )
        },
        "source": NSE_OFFICIAL_SERVER,
        "skin_name": NSE_SKIN_NAME,
        "background_name": NSE_SKIN_NAME,
        "effect_name": NSE_SKIN_NAME,
        "particle_name": NSE_SKIN_NAME,
        "nse": {
            "npm_package": NSE_NPM_PACKAGE,
            "npm_version": version,
            "official_server_item": NSE_OFFICIAL_ENGINE_ITEM,
        }
    });

    Ok((version, metadata, extracted))
}

/// Pure-Rust, safe POSIX ustar/GNU/PAX tar reader (no external `tar.exe` required).
fn extract_tar_entries(tar_bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut entries = BTreeMap::new();
    let mut offset = 0usize;
    let mut total_extracted = 0u64;
    let mut gnu_long_name: Option<String> = None;
    let mut pax_path: Option<String> = None;

    while offset + 512 <= tar_bytes.len() {
        let header = &tar_bytes[offset..offset + 512];
        offset += 512;

        if header.iter().all(|&b| b == 0) {
            break;
        }

        verify_tar_checksum(header)?;
        let size = parse_tar_size(&header[124..136])?;
        if size > MAX_TAR_ENTRY_BYTES {
            bail!("tar entry exceeded {MAX_TAR_ENTRY_BYTES} bytes");
        }
        let padded = ((size as usize) + 511) & !511;
        let data_end = offset
            .checked_add(size as usize)
            .context("tar entry size overflow")?;
        let next_offset = offset
            .checked_add(padded)
            .context("tar entry padded offset overflow")?;
        if data_end > tar_bytes.len() || next_offset > tar_bytes.len() {
            bail!("truncated tar entry payload");
        }
        let data = &tar_bytes[offset..data_end];
        offset = next_offset;

        let typeflag = header[156];
        match typeflag {
            b'L' => {
                // GNU long name
                let raw = String::from_utf8_lossy(data);
                gnu_long_name = Some(raw.trim_end_matches('\0').to_owned());
            }
            b'x' => {
                // PAX extended header for next entry
                let text = std::str::from_utf8(data).context("invalid UTF-8 in PAX header")?;
                for line in text.lines() {
                    if let Some((_, rest)) = line.split_once(' ') {
                        if let Some(value) = rest.strip_prefix("path=") {
                            pax_path = Some(value.to_owned());
                        }
                    }
                }
            }
            b'0' | 0 => {
                let raw_path = if let Some(path) = pax_path.take() {
                    gnu_long_name = None;
                    path
                } else if let Some(path) = gnu_long_name.take() {
                    path
                } else {
                    let name = c_str_field(&header[0..100])?;
                    let is_ustar = header[257..263].starts_with(b"ustar");
                    let prefix = if is_ustar {
                        c_str_field(&header[345..500])?
                    } else {
                        String::new()
                    };
                    if prefix.is_empty() {
                        name
                    } else {
                        format!("{prefix}/{name}")
                    }
                };

                let clean = sanitize_tar_path(&raw_path)?;
                total_extracted = total_extracted.saturating_add(size);
                if total_extracted > MAX_TAR_BYTES {
                    bail!("total extracted tar size exceeded {MAX_TAR_BYTES} bytes");
                }
                entries.insert(clean, data.to_vec());
            }
            _ => {
                // Ignore directories, pax global headers, symlinks, etc.
                gnu_long_name = None;
                pax_path = None;
            }
        }
    }

    Ok(entries)
}

fn verify_tar_checksum(header: &[u8]) -> Result<()> {
    let expected = parse_tar_octal(&header[148..156])?;
    let mut unsigned_sum = 0u64;
    let mut signed_sum = 0i64;
    for (i, &byte) in header.iter().enumerate() {
        let value = if (148..156).contains(&i) { b' ' } else { byte };
        unsigned_sum += value as u64;
        signed_sum += (value as i8) as i64;
    }
    if unsigned_sum == expected || signed_sum == expected as i64 {
        Ok(())
    } else {
        bail!("invalid tar header checksum (expected {expected}, got {unsigned_sum})")
    }
}

fn parse_tar_size(field: &[u8]) -> Result<u64> {
    if let Some(&first) = field.first() {
        if first & 0x80 != 0 {
            let mut value = 0u64;
            for &b in &field[1..] {
                value = value.checked_shl(8).context("tar binary size overflow")? | (b as u64);
            }
            return Ok(value);
        }
    }
    parse_tar_octal(field)
}

fn parse_tar_octal(field: &[u8]) -> Result<u64> {
    let text = std::str::from_utf8(field)
        .context("invalid UTF-8 in tar numeric field")?
        .trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace());
    if text.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(text, 8).with_context(|| format!("invalid octal tar field {text:?}"))
}

fn c_str_field(field: &[u8]) -> Result<String> {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    let s = std::str::from_utf8(&field[..end]).context("invalid UTF-8 in tar path field")?;
    Ok(s.to_owned())
}

fn sanitize_tar_path(raw: &str) -> Result<String> {
    if raw.contains('\0') || raw.contains('\\') {
        bail!("unsafe tar entry path {raw:?}");
    }
    let normalized = raw.strip_prefix("./").unwrap_or(raw);
    let path = Path::new(normalized);
    if path.is_absolute() {
        bail!("absolute tar entry path {raw:?} is not allowed");
    }
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(
                part.to_str()
                    .with_context(|| format!("non-UTF-8 tar path {raw:?}"))?,
            ),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!("unsafe traversal in tar entry path {raw:?}");
            }
        }
    }
    if parts.is_empty() {
        bail!("empty tar entry path");
    }
    Ok(parts.join("/"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Vec<PreId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreId {
    Numeric(u64),
    Alpha(String),
}

fn parse_semver(input: &str) -> Option<SemVer> {
    let trimmed = input.trim();
    let trimmed = trimmed.strip_prefix('v').unwrap_or(trimmed);
    let no_build = trimmed.split('+').next()?;
    let (core, pre_opt) = match no_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (no_build, None),
    };
    let mut core_parts = core.split('.');
    let major = core_parts.next()?.parse().ok()?;
    let minor = core_parts.next()?.parse().ok()?;
    let patch = core_parts.next()?.parse().ok()?;
    if core_parts.next().is_some() {
        return None;
    }
    let prerelease = match pre_opt {
        Some(pre) if !pre.is_empty() => pre
            .split('.')
            .map(|id| match id.parse::<u64>() {
                Ok(n) => PreId::Numeric(n),
                Err(_) => PreId::Alpha(id.to_owned()),
            })
            .collect(),
        Some(_) => return None,
        None => Vec::new(),
    };
    Some(SemVer {
        major,
        minor,
        patch,
        prerelease,
    })
}

/// Compare two SemVer strings according to SemVer 2.0 precedence rules.
pub fn compare_semver(a: &str, b: &str) -> Option<Ordering> {
    let va = parse_semver(a)?;
    let vb = parse_semver(b)?;
    Some(
        va.major
            .cmp(&vb.major)
            .then_with(|| va.minor.cmp(&vb.minor))
            .then_with(|| va.patch.cmp(&vb.patch))
            .then_with(
                || match (va.prerelease.is_empty(), vb.prerelease.is_empty()) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) => {
                        for (pa, pb) in va.prerelease.iter().zip(vb.prerelease.iter()) {
                            let ord = match (pa, pb) {
                                (PreId::Numeric(x), PreId::Numeric(y)) => x.cmp(y),
                                (PreId::Numeric(_), PreId::Alpha(_)) => Ordering::Less,
                                (PreId::Alpha(_), PreId::Numeric(_)) => Ordering::Greater,
                                (PreId::Alpha(x), PreId::Alpha(y)) => x.cmp(y),
                            };
                            if ord != Ordering::Equal {
                                return ord;
                            }
                        }
                        va.prerelease.len().cmp(&vb.prerelease.len())
                    }
                },
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;

    fn make_tar_entry(name: &str, data: &[u8]) -> Vec<u8> {
        let mut header = [0u8; 512];
        assert!(name.len() <= 100);
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..108].copy_from_slice(b"0000644\0");
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        let size_octal = format!("{:011o}\0", data.len());
        header[124..136].copy_from_slice(size_octal.as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let sum: u64 = header.iter().map(|&b| b as u64).sum();
        let checksum_octal = format!("{sum:06o}\0 ");
        header[148..156].copy_from_slice(checksum_octal.as_bytes());

        let mut out = Vec::with_capacity(512 + data.len() + 512);
        out.extend_from_slice(&header);
        out.extend_from_slice(data);
        let rem = data.len() % 512;
        if rem != 0 {
            out.resize(out.len() + (512 - rem), 0);
        }
        out
    }

    fn finish_tar(mut bytes: Vec<u8>) -> Vec<u8> {
        bytes.resize(bytes.len() + 1024, 0);
        bytes
    }

    fn write_fake_engine_bundle(dir: &Path, version: &str, manifest_name: &str) {
        fs::create_dir_all(dir).unwrap();
        let payload = format!("fake-engine-{version}").into_bytes();
        let sha256 = sha256_hex(&payload);
        fs::write(dir.join(NSE_ENGINE_ZIP_FILENAME), &payload).unwrap();
        let manifest = EngineManifest {
            schema_version: 1,
            engine: "Next SEKAI".to_owned(),
            engine_npm_package: NSE_NPM_PACKAGE.to_owned(),
            engine_npm_version: version.to_owned(),
            sonolus_engine_format_version: NSE_ENGINE_FORMAT_VERSION,
            official_engine_item: NSE_OFFICIAL_ENGINE_ITEM.to_owned(),
            official_server: NSE_OFFICIAL_SERVER.to_owned(),
            archive_sha256: sha256,
            archive_bytes: payload.len() as u64,
            tarball_sha256: None,
            tarball_shasum_sha1: None,
            members: BTreeMap::new(),
        };
        fs::write(
            dir.join(manifest_name),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn semver_comparison_handles_core_and_prerelease() {
        assert_eq!(compare_semver("2.19.0", "2.19.0"), Some(Ordering::Equal));
        assert_eq!(compare_semver("2.20.0", "2.19.9"), Some(Ordering::Greater));
        assert_eq!(compare_semver("2.19.0", "2.19.1"), Some(Ordering::Less));
        assert_eq!(
            compare_semver("2.20.0-alpha.1", "2.20.0"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_semver("2.20.0-alpha.2", "2.20.0-alpha.10"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_semver("v2.19.0+build.1", "2.19.0"),
            Some(Ordering::Equal)
        );
        assert_eq!(compare_semver("not-semver", "2.19.0"), None);
    }

    #[test]
    fn tar_reader_extracts_valid_entries_and_rejects_traversal() {
        let mut tar = make_tar_entry("package/package.json", br#"{"version":"2.20.0"}"#);
        tar.extend_from_slice(&make_tar_entry("package/dist/EngineRom", b"rom-bytes"));
        let entries = extract_tar_entries(&finish_tar(tar)).unwrap();
        assert_eq!(
            entries.get("package/dist/EngineRom").map(Vec::as_slice),
            Some(b"rom-bytes".as_slice())
        );

        let evil = finish_tar(make_tar_entry("../escape.txt", b"nope"));
        assert!(extract_tar_entries(&evil).is_err());
    }

    #[test]
    fn extract_engine_payload_from_tar_gz_builds_expected_layout() {
        let pkg = serde_json::to_vec(&json!({
            "name": NSE_NPM_PACKAGE,
            "version": "2.20.0",
            "exports": {
                "./EngineConfiguration": "./dist/EngineConfiguration",
                "./EnginePlayData": "./dist/EnginePlayData",
                "./EnginePreviewData": "./dist/EnginePreviewData",
                "./EngineRom": "./dist/EngineRom",
                "./EngineTutorialData": "./dist/EngineTutorialData",
                "./EngineWatchData": "./dist/EngineWatchData",
                "./EngineThumbnail": "./dist/thumbnail.png"
            }
        }))
        .unwrap();
        let mut tar = make_tar_entry("package/package.json", &pkg);
        for rel in [
            "package/dist/EngineConfiguration",
            "package/dist/EnginePlayData",
            "package/dist/EnginePreviewData",
            "package/dist/EngineRom",
            "package/dist/EngineTutorialData",
            "package/dist/EngineWatchData",
            "package/dist/thumbnail.png",
        ] {
            tar.extend_from_slice(&make_tar_entry(rel, rel.as_bytes()));
        }
        let tar = finish_tar(tar);
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&tar).unwrap();
        let tar_gz = gz.finish().unwrap();

        let (version, metadata, assets) = extract_engine_payload_from_tar_gz(&tar_gz).unwrap();
        assert_eq!(version, "2.20.0");
        assert_eq!(metadata["name"], "next-sekai");
        assert_eq!(metadata["version"], NSE_ENGINE_FORMAT_VERSION);
        assert_eq!(metadata["nse"]["npm_version"], "2.20.0");
        assert_eq!(assets.len(), 7);
        assert!(assets.contains_key("thumbnail.png"));
    }

    #[test]
    fn cached_archive_hash_follows_a_replaced_file() {
        let path = std::env::temp_dir().join(format!("sono-hash-cache-{}", std::process::id()));
        fs::write(&path, b"first").unwrap();
        let first = cached_sha256_file(&path).unwrap();
        assert_eq!(cached_sha256_file(&path).unwrap(), first);
        fs::write(&path, b"second, and longer").unwrap();
        let second = cached_sha256_file(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_ne!(second.0, first.0);
        assert_eq!(second.1, 18);
        assert!(cached_sha256_file(&path).is_err());
    }

    #[test]
    fn cached_archive_hash_is_not_kept_for_a_file_just_written() {
        let path = std::env::temp_dir().join(format!("sono-hash-fresh-{}", std::process::id()));
        fs::write(&path, b"one").unwrap();
        let first = cached_sha256_file(&path).unwrap();
        let written = fs::metadata(&path).unwrap().modified().unwrap();
        // The same size and time as before, as a coarse file clock would report them.
        fs::write(&path, b"two").unwrap();
        let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_modified(written).unwrap();
        drop(file);
        let second = cached_sha256_file(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_ne!(second.0, first.0);
    }

    #[test]
    fn sha1_verification_rejects_mismatch() {
        let err = verify_sha1_hex(b"hello", "0000000000000000000000000000000000000000", "blob");
        assert!(err.is_err());
        let expected = hex::encode(Sha1::digest(b"hello"));
        verify_sha1_hex(b"hello", &expected, "blob").unwrap();
    }

    #[test]
    fn fallback_resolution_prefers_newer_verified_cache_over_bundled() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        let bundled = tmp.path().join("bundled");

        // Only bundled present.
        write_fake_engine_bundle(&bundled, "2.19.0", BUNDLED_ENGINE_MANIFEST_FILENAME);
        let status = read_local_nse_status_in(&cache, Some(&bundled));
        assert_eq!(status.engine.source, NseAssetSource::Bundled);
        assert_eq!(status.engine.version.as_deref(), Some("2.19.0"));

        // Newer valid cache supersedes bundled.
        write_fake_engine_bundle(&cache, "2.20.0", NSE_ENGINE_MANIFEST_FILENAME);
        let status = read_local_nse_status_in(&cache, Some(&bundled));
        assert_eq!(status.engine.source, NseAssetSource::UpdatedCache);
        assert_eq!(status.engine.version.as_deref(), Some("2.20.0"));

        // Newer bundled supersedes older cache.
        write_fake_engine_bundle(&bundled, "2.21.0", BUNDLED_ENGINE_MANIFEST_FILENAME);
        let status = read_local_nse_status_in(&cache, Some(&bundled));
        assert_eq!(status.engine.source, NseAssetSource::Bundled);
        assert_eq!(status.engine.version.as_deref(), Some("2.21.0"));

        // Corrupted cache falls back cleanly to bundled.
        write_fake_engine_bundle(&cache, "2.99.0", NSE_ENGINE_MANIFEST_FILENAME);
        fs::write(cache.join(NSE_ENGINE_ZIP_FILENAME), b"corrupted").unwrap();
        let status = read_local_nse_status_in(&cache, Some(&bundled));
        assert_eq!(status.engine.source, NseAssetSource::Bundled);
        assert_eq!(status.engine.version.as_deref(), Some("2.21.0"));
    }

    #[test]
    fn skin_update_check_detects_version_and_hash_changes() {
        let hashes = NseSkinHashes {
            data: "aaa".to_owned(),
            texture: "bbb".to_owned(),
            thumbnail: "ccc".to_owned(),
        };
        let local = NseSkinStatus {
            source: NseAssetSource::Bundled,
            path: None,
            name: Some(NSE_SKIN_NAME.to_owned()),
            version: Some(4),
            archive_sha256: None,
            archive_bytes: None,
            hashes: Some(hashes),
        };
        let same_api = json!({
            "item": {
                "name": NSE_SKIN_NAME,
                "version": 4,
                "data": { "hash": "aaa" },
                "texture": { "hash": "bbb" },
                "thumbnail": { "hash": "ccc" }
            }
        });
        let check = evaluate_skin_update_check(&local, &same_api).unwrap();
        assert!(!check.update_available);
        assert!(check.hashes_match);

        let changed_hash_api = json!({
            "item": {
                "name": NSE_SKIN_NAME,
                "version": 4,
                "data": { "hash": "ddd" },
                "texture": { "hash": "bbb" },
                "thumbnail": { "hash": "ccc" }
            }
        });
        let check = evaluate_skin_update_check(&local, &changed_hash_api).unwrap();
        assert!(check.update_available);
        assert!(!check.hashes_match);
    }

    fn write_fake_defaults_bundle(dir: &Path, effect_v: u64, particle_v: u64, background_v: u64) {
        fs::create_dir_all(dir).unwrap();
        let payload = format!("fake-defaults-{effect_v}-{particle_v}-{background_v}").into_bytes();
        let sha256 = sha256_hex(&payload);
        fs::write(dir.join(NSE_DEFAULTS_SCP_FILENAME), &payload).unwrap();
        let manifest = DefaultsManifest {
            schema_version: 1,
            bundle: "Next SEKAI Defaults".to_owned(),
            official_items: vec![
                DefaultsOfficialItem {
                    kind: "effects".to_owned(),
                    name: NSE_OFFICIAL_ENGINE_ITEM.to_owned(),
                    title: String::new(),
                    subtitle: String::new(),
                    author: String::new(),
                    version: effect_v,
                    source: String::new(),
                },
                DefaultsOfficialItem {
                    kind: "particles".to_owned(),
                    name: NSE_OFFICIAL_ENGINE_ITEM.to_owned(),
                    title: String::new(),
                    subtitle: String::new(),
                    author: String::new(),
                    version: particle_v,
                    source: String::new(),
                },
                DefaultsOfficialItem {
                    kind: "backgrounds".to_owned(),
                    name: NSE_OFFICIAL_ENGINE_ITEM.to_owned(),
                    title: String::new(),
                    subtitle: String::new(),
                    author: String::new(),
                    version: background_v,
                    source: String::new(),
                },
            ],
            server: NSE_OFFICIAL_SERVER.to_owned(),
            archive_sha256: sha256,
            archive_bytes: payload.len() as u64,
            contents: BTreeMap::new(),
        };
        fs::write(
            dir.join(NSE_DEFAULTS_MANIFEST_FILENAME),
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn embedded_nse_bundle_extracts_atomically_when_cache_and_bundled_are_absent() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        let embedded = cache.join("embedded");

        let engine = resolve_active_engine_with_embedded(&cache, None, &embedded);
        assert_eq!(engine.source, NseAssetSource::Embedded);
        let engine_path = engine.path.expect("embedded engine path");
        assert!(engine_path.is_file());
        assert_eq!(
            engine_path.file_name().and_then(|n| n.to_str()),
            Some(NSE_ENGINE_ZIP_FILENAME)
        );
        let (actual_sha, actual_len) = cached_sha256_file(&engine_path).unwrap();
        assert_eq!(Some(actual_sha), engine.archive_sha256);
        assert_eq!(Some(actual_len), engine.archive_bytes);

        let skin = resolve_active_skin_with_embedded(&cache, None, &embedded);
        assert_eq!(skin.source, NseAssetSource::Embedded);
        let skin_path = skin.path.expect("embedded skin path");
        assert!(skin_path.is_file());
        let (skin_sha, skin_len) = cached_sha256_file(&skin_path).unwrap();
        assert_eq!(Some(skin_sha), skin.archive_sha256);
        assert_eq!(Some(skin_len), skin.archive_bytes);

        let defaults = resolve_active_defaults_with_embedded(&cache, None, &embedded);
        assert_eq!(defaults.source, NseAssetSource::Embedded);
        let defaults_path = defaults.path.expect("embedded defaults path");
        assert!(defaults_path.is_file());
        assert_eq!(
            defaults_path.file_name().and_then(|n| n.to_str()),
            Some(NSE_DEFAULTS_SCP_FILENAME)
        );
        let (defaults_sha, defaults_len) = cached_sha256_file(&defaults_path).unwrap();
        assert_eq!(defaults_len, 6_653_575);
        assert_eq!(
            defaults_sha,
            "0734dc5cf5ad522fd2d7a36c10a0b5492f5b0708e30c2c71b27d45392bd363ac"
        );
        assert_eq!(Some(defaults_sha), defaults.archive_sha256);
        assert_eq!(Some(defaults_len), defaults.archive_bytes);
        assert_eq!(defaults.items.len(), 3);

        // Updated cache with newer versions supersedes embedded without deleting embedded.
        write_fake_engine_bundle(&cache, "9.99.0", NSE_ENGINE_MANIFEST_FILENAME);
        let updated = resolve_active_engine_with_embedded(&cache, None, &embedded);
        assert_eq!(updated.source, NseAssetSource::UpdatedCache);
        assert_eq!(updated.version.as_deref(), Some("9.99.0"));

        write_fake_defaults_bundle(&cache, 99, 99, 99);
        let updated_defaults = resolve_active_defaults_with_embedded(&cache, None, &embedded);
        assert_eq!(updated_defaults.source, NseAssetSource::UpdatedCache);
        assert!(updated_defaults.items.iter().all(|i| i.version == 99));

        // Corrupted cache falls back cleanly to embedded.
        fs::write(cache.join(NSE_DEFAULTS_SCP_FILENAME), b"corrupted").unwrap();
        let fallback_defaults = resolve_active_defaults_with_embedded(&cache, None, &embedded);
        assert_eq!(fallback_defaults.source, NseAssetSource::Embedded);
        assert_eq!(fallback_defaults.archive_bytes, Some(6_653_575));

        // On-disk bundled dir supersedes embedded when no newer cache exists.
        let bundled = tmp.path().join("bundled");
        write_fake_engine_bundle(&bundled, "2.25.0", BUNDLED_ENGINE_MANIFEST_FILENAME);
        write_fake_defaults_bundle(&bundled, 10, 10, 10);
        let empty_cache = tmp.path().join("empty-cache");
        let on_disk = resolve_active_engine_with_embedded(&empty_cache, Some(&bundled), &embedded);
        assert_eq!(on_disk.source, NseAssetSource::Bundled);
        assert_eq!(on_disk.version.as_deref(), Some("2.25.0"));
        let on_disk_defaults =
            resolve_active_defaults_with_embedded(&empty_cache, Some(&bundled), &embedded);
        assert_eq!(on_disk_defaults.source, NseAssetSource::Bundled);
        assert!(on_disk_defaults.items.iter().all(|i| i.version == 10));
    }
}
