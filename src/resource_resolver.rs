//! Unified local chart resource resolver with bounded in-memory caching.
//!
//! Provides a single source of truth for native preview, native export, `egui`,
//! experimental desktop UI, and headless CLI so explicit user overrides always
//! win, default engines auto-resolve consistently via `nse_updater`, standalone
//! `LevelData` files stay supported without metadata, and presentation metadata
//! is populated once from already-resolved resources.

use crate::{
    chart_acquisition::{detect_chart_source, ChartSource},
    chart_presentation::{resolve_metadata, ChartMetadataOverrides, ResolvedChartMetadata},
    formats::load_level,
    nse_updater::resolve_active_nse_engine_path,
};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
};

const DEFAULT_CACHE_CAPACITY: usize = 64;

/// How the level data input was supplied on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LevelDataSource {
    ZipPackage,
    Directory,
    StandaloneFile,
}

/// Complete, validated set of chart resources ready for preview or export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedChartResources {
    pub engine_path: PathBuf,
    pub engine_is_default: bool,
    pub level_path: PathBuf,
    pub level_data_source: LevelDataSource,
    pub bgm_path: Option<PathBuf>,
    pub cover_path: Option<PathBuf>,
    pub metadata: ResolvedChartMetadata,
    pub server: Option<ChartSource>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ResourceCacheKey {
    level_path: PathBuf,
    engine_override: Option<PathBuf>,
    cover_override: Option<PathBuf>,
    music_override: Option<PathBuf>,
}

/// Bounded in-memory cache of resolved chart resources keyed by canonicalized
/// `(level_path, engine_override, cover_override, music_override)`.
#[derive(Debug)]
pub struct ResourceCache {
    capacity: usize,
    entries: HashMap<ResourceCacheKey, ResolvedChartResources>,
    order: VecDeque<ResourceCacheKey>,
    hits: u64,
    misses: u64,
}

impl Default for ResourceCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ResourceCache {
    /// Create a cache with the default capacity (64 entries).
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_CACHE_CAPACITY)
    }

    /// Create a cache bounded to `capacity` entries (clamped to at least 1).
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: HashMap::new(),
            order: VecDeque::new(),
            hits: 0,
            misses: 0,
        }
    }

    /// Number of cache hits since creation or last [`Self::clear`].
    pub fn hits(&self) -> u64 {
        self.hits
    }

    /// Number of cache misses since creation or last [`Self::clear`].
    pub fn misses(&self) -> u64 {
        self.misses
    }

    /// Current number of cached entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when the cache holds no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Clear all cached entries and reset hit/miss counters.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.hits = 0;
        self.misses = 0;
    }

    fn get(&mut self, key: &ResourceCacheKey) -> Option<ResolvedChartResources> {
        if let Some(value) = self.entries.get(key) {
            self.hits += 1;
            Some(value.clone())
        } else {
            self.misses += 1;
            None
        }
    }

    fn insert(&mut self, key: ResourceCacheKey, value: ResolvedChartResources) {
        if self.entries.contains_key(&key) {
            self.entries.insert(key, value);
            return;
        }
        while self.entries.len() >= self.capacity {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            } else {
                break;
            }
        }
        self.order.push_back(key.clone());
        self.entries.insert(key, value);
    }
}

fn non_empty_path(path: Option<&Path>) -> Option<&Path> {
    path.filter(|p| !p.as_os_str().is_empty())
}

fn canonicalize_or_owned(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn classify_level_source(level_path: &Path) -> LevelDataSource {
    if level_path.is_dir() {
        LevelDataSource::Directory
    } else if level_path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
    {
        LevelDataSource::ZipPackage
    } else {
        LevelDataSource::StandaloneFile
    }
}

/// Resolve local chart resources through a single authoritative path.
///
/// Rules:
/// - Explicit user overrides always win and missing explicit `engine_override`
///   paths return an actionable `Err` (never silently substituted).
/// - When `engine_override` is `None` or empty, auto-resolves via
///   [`resolve_active_nse_engine_path`].
/// - Loads `LevelData` metadata via [`load_level`] for `.zip` packages and
///   directories; standalone `.json`/`.json.gz` files remain supported without
///   metadata.
/// - Missing optional assets (`bgm`, `cover`) record actionable warnings
///   instead of failing resolution.
pub fn resolve_local_chart_resources(
    cache: &mut ResourceCache,
    level_path: &Path,
    engine_override: Option<&Path>,
    music_override: Option<&Path>,
    cover_override: Option<&Path>,
    metadata_overrides: &ChartMetadataOverrides,
) -> Result<ResolvedChartResources> {
    if level_path.as_os_str().is_empty() {
        bail!("level path is empty; select a chart .zip, directory, or LevelData file");
    }
    if !level_path.exists() {
        bail!(
            "level path does not exist: {} (verify the file was not moved or deleted)",
            level_path.display()
        );
    }

    let explicit_engine = non_empty_path(engine_override);
    let explicit_music = non_empty_path(music_override);
    let explicit_cover = non_empty_path(cover_override);

    if let Some(engine) = explicit_engine {
        if !engine.exists() {
            bail!(
                "explicit engine override does not exist: {} (clear the override to use the default NSE engine or select a valid engine path)",
                engine.display()
            );
        }
    }

    let cache_key = ResourceCacheKey {
        level_path: canonicalize_or_owned(level_path),
        engine_override: explicit_engine.map(canonicalize_or_owned),
        cover_override: explicit_cover.map(canonicalize_or_owned),
        music_override: explicit_music.map(canonicalize_or_owned),
    };
    if let Some(cached) = cache.get(&cache_key) {
        return Ok(cached);
    }

    let (engine_path, engine_is_default) = if let Some(engine) = explicit_engine {
        (canonicalize_or_owned(engine), false)
    } else {
        let resolved = resolve_active_nse_engine_path().ok_or_else(|| {
            anyhow::anyhow!(
                "no default NSE engine could be resolved; provide an explicit engine path or install/update the bundled NSE engine"
            )
        })?;
        (resolved, true)
    };

    let level_data_source = classify_level_source(level_path);
    let mut warnings = Vec::new();

    let level_metadata = match level_data_source {
        LevelDataSource::ZipPackage | LevelDataSource::Directory => match load_level(level_path) {
            Ok(level) => level.metadata,
            Err(err) => {
                warnings.push(format!(
                    "could not read chart metadata from {}: {err}",
                    level_path.display()
                ));
                None
            }
        },
        LevelDataSource::StandaloneFile => None,
    };

    let bgm_path = match explicit_music {
        Some(path) if path.exists() => Some(canonicalize_or_owned(path)),
        Some(path) => {
            warnings.push(format!(
                "optional BGM override does not exist: {}",
                path.display()
            ));
            None
        }
        None => None,
    };

    let cover_candidate = explicit_cover.or_else(|| metadata_overrides.cover_path.as_deref());
    let cover_path = match non_empty_path(cover_candidate) {
        Some(path) if path.exists() => Some(canonicalize_or_owned(path)),
        Some(path) => {
            warnings.push(format!(
                "optional jacket/cover image does not exist: {}",
                path.display()
            ));
            None
        }
        None => None,
    };

    let mut metadata = resolve_metadata(metadata_overrides, level_metadata.as_ref());
    if cover_path.is_some() {
        metadata.cover_path = cover_path.clone();
    }

    let server = level_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .and_then(|stem| detect_chart_source(stem, None));

    let resolved = ResolvedChartResources {
        engine_path,
        engine_is_default,
        level_path: canonicalize_or_owned(level_path),
        level_data_source,
        bgm_path,
        cover_path,
        metadata,
        server,
        warnings,
    };

    cache.insert(cache_key, resolved.clone());
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sono-resource-resolver-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn cold_miss_then_warm_hit_returns_identical_result() {
        let dir = temp_test_dir("cache-hit");
        let level_file = dir.join("sekai-best-42.json");
        let engine_file = dir.join("engine.scp");
        fs::write(&level_file, br#"{"bgmOffset":0,"entities":[]}"#).unwrap();
        fs::write(&engine_file, b"stub-engine").unwrap();

        let mut cache = ResourceCache::new();
        let overrides = ChartMetadataOverrides {
            title: Some("Cached Track".to_owned()),
            ..Default::default()
        };

        let first = resolve_local_chart_resources(
            &mut cache,
            &level_file,
            Some(&engine_file),
            None,
            None,
            &overrides,
        )
        .unwrap();
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 0);
        assert_eq!(cache.len(), 1);

        let second = resolve_local_chart_resources(
            &mut cache,
            &level_file,
            Some(&engine_file),
            None,
            None,
            &overrides,
        )
        .unwrap();
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 1);
        assert_eq!(first, second);
        assert!(!first.engine_is_default);
        assert_eq!(
            first.server.as_ref().map(|s| s.id.as_str()),
            Some("sekai_best")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn explicit_missing_engine_override_returns_actionable_error() {
        let dir = temp_test_dir("missing-engine");
        let level_file = dir.join("chart.json");
        let missing_engine = dir.join("does-not-exist.scp");
        fs::write(&level_file, br#"{"bgmOffset":0,"entities":[]}"#).unwrap();

        let mut cache = ResourceCache::new();
        let err = resolve_local_chart_resources(
            &mut cache,
            &level_file,
            Some(&missing_engine),
            None,
            None,
            &ChartMetadataOverrides::default(),
        )
        .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("explicit engine override does not exist"));
        assert!(msg.contains("clear the override"));
        assert_eq!(cache.len(), 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn standalone_json_and_gz_resolve_without_metadata_and_apply_overrides() {
        let dir = temp_test_dir("standalone");
        let json_file = dir.join("standalone.json");
        let gz_file = dir.join("standalone.json.gz");
        let engine_file = dir.join("engine.scp");
        let missing_bgm = dir.join("missing.mp3");
        let missing_cover = dir.join("missing.png");
        fs::write(&json_file, br#"{"bgmOffset":0,"entities":[]}"#).unwrap();
        fs::write(&gz_file, b"fake-gz-placeholder").unwrap();
        fs::write(&engine_file, b"stub-engine").unwrap();

        let overrides = ChartMetadataOverrides {
            title: Some("Manual Title".to_owned()),
            artists: Some("Manual Artist".to_owned()),
            author: Some("Manual Charter".to_owned()),
            difficulty: Some("Expert".to_owned()),
            level: Some("28".to_owned()),
            ..Default::default()
        };

        let mut cache = ResourceCache::new();
        for path in [&json_file, &gz_file] {
            let resolved = resolve_local_chart_resources(
                &mut cache,
                path,
                Some(&engine_file),
                Some(&missing_bgm),
                Some(&missing_cover),
                &overrides,
            )
            .unwrap();
            assert_eq!(resolved.level_data_source, LevelDataSource::StandaloneFile);
            assert_eq!(resolved.metadata.title.as_deref(), Some("Manual Title"));
            assert_eq!(resolved.metadata.artists.as_deref(), Some("Manual Artist"));
            assert_eq!(resolved.metadata.author.as_deref(), Some("Manual Charter"));
            assert_eq!(resolved.metadata.difficulty.as_deref(), Some("Expert"));
            assert_eq!(resolved.metadata.level.as_deref(), Some("28"));
            assert!(resolved.bgm_path.is_none());
            assert!(resolved.cover_path.is_none());
            assert_eq!(resolved.warnings.len(), 2);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_clear_resets_counters_and_reresolves() {
        let dir = temp_test_dir("cache-clear");
        let level_file = dir.join("chart.json");
        let engine_file = dir.join("engine.scp");
        fs::write(&level_file, br#"{"bgmOffset":0,"entities":[]}"#).unwrap();
        fs::write(&engine_file, b"stub-engine").unwrap();

        let mut cache = ResourceCache::new();
        let overrides = ChartMetadataOverrides::default();
        resolve_local_chart_resources(
            &mut cache,
            &level_file,
            Some(&engine_file),
            None,
            None,
            &overrides,
        )
        .unwrap();
        resolve_local_chart_resources(
            &mut cache,
            &level_file,
            Some(&engine_file),
            None,
            None,
            &overrides,
        )
        .unwrap();
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 1);

        cache.clear();
        assert!(cache.is_empty());
        assert_eq!(cache.misses(), 0);
        assert_eq!(cache.hits(), 0);

        resolve_local_chart_resources(
            &mut cache,
            &level_file,
            Some(&engine_file),
            None,
            None,
            &overrides,
        )
        .unwrap();
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 0);
        assert_eq!(cache.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cold_and_warm_cache_resolve_identically() {
        let dir = temp_test_dir("cold-warm-parity");
        let level_file = dir.join("chcy-99.json");
        let engine_file = dir.join("engine.scp");
        let bgm_file = dir.join("music.mp3");
        let cover_file = dir.join("cover.png");
        fs::write(&level_file, br#"{"bgmOffset":0,"entities":[]}"#).unwrap();
        fs::write(&engine_file, b"stub-engine-bytes").unwrap();
        fs::write(&bgm_file, b"stub-bgm").unwrap();
        fs::write(&cover_file, b"stub-cover").unwrap();

        let overrides = ChartMetadataOverrides {
            title: Some("Parity Track".to_owned()),
            author: Some("Parity Charter".to_owned()),
            ..Default::default()
        };

        let mut cache = ResourceCache::new();
        let cold = resolve_local_chart_resources(
            &mut cache,
            &level_file,
            Some(&engine_file),
            Some(&bgm_file),
            Some(&cover_file),
            &overrides,
        )
        .unwrap();
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 0);

        let warm = resolve_local_chart_resources(
            &mut cache,
            &level_file,
            Some(&engine_file),
            Some(&bgm_file),
            Some(&cover_file),
            &overrides,
        )
        .unwrap();
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 1);
        assert_eq!(cold, warm);
        assert_eq!(cold.engine_path, warm.engine_path);
        assert_eq!(cold.level_path, warm.level_path);
        assert_eq!(cold.bgm_path, warm.bgm_path);
        assert_eq!(cold.cover_path, warm.cover_path);
        assert_eq!(
            cold.server.as_ref().map(|s| s.id.as_str()),
            Some("chart_cyanvas")
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
