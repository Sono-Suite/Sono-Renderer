use super::*;

#[cfg(windows)]
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct CacheManifest {
    pub(super) format: String,
    pub(super) schema: u32,
    pub(super) cache_key: String,
    pub(super) renderer_version: String,
    pub(super) created_unix_ms: u128,
    pub(super) compiler_backend: String,
    pub(super) runtime_abi: String,
    pub(super) rustc_identity: String,
    pub(super) target: String,
    pub(super) flags: String,
    pub(super) graph_sha1: String,
    pub(super) graph_len: usize,
    pub(super) library_name: String,
    pub(super) library_sha1: String,
    pub(super) library_len: u64,
    pub(super) metadata_name: String,
    pub(super) metadata_sha1: String,
    pub(super) metadata_len: usize,
    pub(super) region_count: u64,
    pub(super) original_compile_ms: u128,
}

#[cfg(windows)]
#[derive(Serialize, Deserialize)]
pub(super) struct CachedRegionMetadata {
    root: usize,
    cut_nodes: Vec<usize>,
    cut_depths: Vec<usize>,
    metrics: RegionMetrics,
    function_counts: Vec<(u8, u64)>,
    function_dispatch_count: u64,
    compiled_nodes: Vec<usize>,
}

#[cfg(windows)]
#[derive(Serialize, Deserialize)]
pub(super) struct CachedProgramMetadata {
    pub(super) schema: u32,
    pub(super) graph_sha1: String,
    #[serde(default)]
    pub(super) compiled_operations: Option<u64>,
    #[serde(default)]
    pub(super) eligible_operations: Option<u64>,
    pub(super) regions: Vec<CachedRegionMetadata>,
}

#[cfg(windows)]
pub(super) struct CacheIdentity {
    pub(super) graph_bytes: Vec<u8>,
    pub(super) digest: String,
    pub(super) graph_sha1: String,
    pub(super) rustc_identity: String,
    pub(super) target: String,
    directory: std::path::PathBuf,
    pub(super) identity_time: Duration,
}

#[cfg(windows)]
pub(super) const CACHE_ENTRY_FORMAT: &str = "sono-renderer-cache-entry";
#[cfg(windows)]
pub(super) const CACHE_MANIFEST_SCHEMA: u32 = 4;
#[cfg(windows)]
const MAX_CACHE_MANIFEST_BYTES: u64 = 1024 * 1024;
#[cfg(windows)]
pub(super) const MAX_CACHE_PAYLOAD_BYTES: u64 = 256 * 1024 * 1024;

pub(super) fn cache_root() -> std::path::PathBuf {
    #[cfg(all(windows, test))]
    {
        test_cache_base()
            .join("appdata")
            .join("Sono-Renderer")
            .join("cache")
            .join("sono-gcc-v2")
    }
    #[cfg(not(all(windows, test)))]
    {
        crate::store_paths::cache_root().join("sono-gcc-v2")
    }
}

pub(super) fn fallback_cache_root() -> std::path::PathBuf {
    #[cfg(all(windows, test))]
    {
        test_cache_base()
            .join("temp")
            .join("Sono-Renderer")
            .join("cache")
            .join("sono-gcc-v2")
    }
    #[cfg(not(all(windows, test)))]
    {
        std::env::temp_dir()
            .join("Sono-Renderer")
            .join("cache")
            .join("sono-gcc-v2")
    }
}

#[cfg(all(windows, test))]
static TEST_CACHE_ROOT: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();

#[cfg(all(windows, test))]
pub(super) fn test_cache_base() -> std::path::PathBuf {
    TEST_CACHE_ROOT
        .get_or_init(|| tempfile::tempdir().expect("creating isolated Sono-GCC test cache"))
        .path()
        .to_path_buf()
}

pub(crate) fn persistent_cache_roots() -> Vec<(String, std::path::PathBuf)> {
    #[cfg(windows)]
    {
        let mut roots = vec![("appdata".to_owned(), cache_root())];
        let fallback = fallback_cache_root();
        if roots.iter().all(|(_, root)| root != &fallback) {
            roots.push(("temp".to_owned(), fallback));
        }
        roots
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(windows)]
pub(crate) fn load_cached_watch_graph(store: &str, key: &str) -> Result<Vec<EngineNode>> {
    use anyhow::Context;
    crate::cache_manager::validate_key(key)?;
    let root = persistent_cache_roots()
        .into_iter()
        .find_map(|(candidate, root)| (candidate == store).then_some(root))
        .context("persistent cache store is unavailable")?;
    let directory = root.join(key);
    let Some(lease) = crate::cache_manager::entry_lock_if_present(
        &root,
        key,
        crate::cache_manager::EntryLockMode::Shared,
    )?
    else {
        bail!("cache entry {key} was not found");
    };
    let result = (|| {
        match std::fs::symlink_metadata(&directory) {
            Ok(meta) if meta.file_type().is_dir() && !meta.file_type().is_symlink() => {}
            _ => bail!("cache entry directory is missing or unsafe"),
        }
        let manifest_path = directory.join("manifest.json");
        let manifest_info =
            std::fs::symlink_metadata(&manifest_path).context("cache manifest is missing")?;
        if !manifest_info.file_type().is_file()
            || manifest_info.file_type().is_symlink()
            || manifest_info.len() > MAX_CACHE_MANIFEST_BYTES
        {
            bail!("cache manifest is unsafe or too large");
        }
        let manifest: CacheManifest = serde_json::from_slice(&std::fs::read(&manifest_path)?)
            .context("parsing cache manifest")?;
        if manifest.schema != CACHE_MANIFEST_SCHEMA || manifest.cache_key != key {
            bail!("cache graph cannot be rebuilt from an incompatible manifest");
        }
        let graph_path = directory.join("graph.json");
        let graph_info =
            std::fs::symlink_metadata(&graph_path).context("cached graph payload is missing")?;
        if !graph_info.file_type().is_file()
            || graph_info.file_type().is_symlink()
            || graph_info.len() > MAX_CACHE_PAYLOAD_BYTES
            || graph_info.len() != manifest.graph_len as u64
        {
            bail!("cached graph payload is unsafe or has an invalid length");
        }
        let bytes = std::fs::read(&graph_path).context("reading cached Watch graph")?;
        if sha1_hex(&bytes) != manifest.graph_sha1
            || graph_key_from_manifest(&manifest, &bytes) != key
        {
            bail!("cached graph identity or checksum is invalid");
        }
        serde_json::from_slice(&bytes).context("decoding cached Watch graph")
    })();
    lease.unlock()?;
    result
}

#[cfg(not(windows))]
pub(crate) fn load_cached_watch_graph(_store: &str, _key: &str) -> Result<Vec<EngineNode>> {
    bail!("persistent Sono-GCC cache is available only on Windows")
}

/// Remove Sono-GCC's persistent compiled-code cache. The cache is fully
/// reproducible and will be rebuilt on the next precompile/render.
#[cfg(windows)]
pub fn clear_persistent_cache() -> anyhow::Result<bool> {
    let report = crate::cache_manager::clear(false)?;
    if report.skipped_active != 0 {
        bail!(
            "left {} active Sono-GCC cache entr{} untouched",
            report.skipped_active,
            if report.skipped_active == 1 {
                "y"
            } else {
                "ies"
            }
        );
    }
    Ok(report.removed_entries != 0)
}

#[cfg(not(windows))]
pub fn clear_persistent_cache() -> anyhow::Result<bool> {
    anyhow::bail!("Sono-GCC persistent cache is available only on Windows")
}

#[cfg(windows)]
pub(crate) fn inspect_persistent_cache() -> Result<Vec<crate::cache_manager::CacheEntry>> {
    let mut entries = Vec::new();
    for (store, root) in persistent_cache_roots() {
        match std::fs::symlink_metadata(&root) {
            Ok(metadata) if metadata.file_type().is_dir() && !metadata.file_type().is_symlink() => {
            }
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(error).with_context(|| format!("reading cache root {}", root.display()))
            }
        }
        for item in std::fs::read_dir(&root)
            .with_context(|| format!("scanning cache root {}", root.display()))?
        {
            let item = item?;
            let kind = item.file_type()?;
            let key = item.file_name().to_string_lossy().into_owned();
            if !kind.is_dir()
                || kind.is_symlink()
                || key.len() != 40
                || !key.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                continue;
            }
            if let Some(entry) = inspect_cache_entry(&store, &root, &key, false)? {
                entries.push(entry);
            }
        }
    }
    entries.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(entries)
}

#[cfg(not(windows))]
pub(crate) fn inspect_persistent_cache() -> Result<Vec<crate::cache_manager::CacheEntry>> {
    Ok(Vec::new())
}

#[cfg(windows)]
pub(crate) fn validate_persistent_cache() -> Result<Vec<crate::cache_manager::CacheEntry>> {
    let mut entries = Vec::new();
    for (store, root) in persistent_cache_roots() {
        let Ok(root_info) = std::fs::symlink_metadata(&root) else {
            continue;
        };
        if !root_info.file_type().is_dir() || root_info.file_type().is_symlink() {
            continue;
        }
        for item in std::fs::read_dir(&root)? {
            let item = item?;
            let kind = item.file_type()?;
            let key = item.file_name().to_string_lossy().into_owned();
            if kind.is_dir()
                && !kind.is_symlink()
                && key.len() == 40
                && key.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                if let Some(entry) = inspect_cache_entry(&store, &root, &key, true)? {
                    entries.push(entry);
                }
            }
        }
    }
    entries.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(entries)
}

#[cfg(windows)]
pub(crate) fn validate_persistent_cache_entry(
    store: &str,
    key: &str,
) -> Result<Option<crate::cache_manager::CacheEntry>> {
    let Some((_, root)) = persistent_cache_roots()
        .into_iter()
        .find(|(candidate, _)| candidate == store)
    else {
        return Ok(None);
    };
    inspect_cache_entry(store, &root, key, true)
}

#[cfg(not(windows))]
pub(crate) fn validate_persistent_cache() -> Result<Vec<crate::cache_manager::CacheEntry>> {
    Ok(Vec::new())
}

#[cfg(not(windows))]
pub(crate) fn validate_persistent_cache_entry(
    _store: &str,
    _key: &str,
) -> Result<Option<crate::cache_manager::CacheEntry>> {
    Ok(None)
}

#[cfg(windows)]
fn inspect_cache_entry(
    store: &str,
    root: &std::path::Path,
    key: &str,
    validate: bool,
) -> Result<Option<crate::cache_manager::CacheEntry>> {
    use crate::cache_manager::{CacheEntry, CacheEntryStatus};

    let directory = root.join(key);
    let _lock = crate::cache_manager::try_entry_inspection_lock(root, key)?;
    let dir_info = match std::fs::symlink_metadata(&directory) {
        Ok(metadata) if metadata.file_type().is_dir() && !metadata.file_type().is_symlink() => {
            metadata
        }
        Ok(_) => return Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error)
                .with_context(|| format!("reading cache entry {}", directory.display()))
        }
    };
    let size_bytes = crate::cache_manager::directory_size(&directory)?;
    let last_used_unix_ms = std::fs::metadata(directory.join("last-used"))
        .ok()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(system_time_unix_ms);
    let mut status = CacheEntryStatus::Corrupt;
    let mut diagnostic = None;
    let mut schema = None;
    let mut target = None;
    let mut created_unix_ms = dir_info.created().ok().and_then(system_time_unix_ms);

    let validation = if validate {
        inspect_cache_payload(&directory, key)
    } else {
        inspect_cache_manifest(&directory, key).and_then(|manifest| {
            let compatible = cache_manifest_is_compatible(&manifest)?;
            Ok((manifest, compatible))
        })
    };
    match validation {
        Ok((manifest, compatible)) => {
            schema = Some(manifest.schema);
            target = Some(manifest.target.clone());
            created_unix_ms = Some(manifest.created_unix_ms);
            if compatible {
                status = if validate {
                    CacheEntryStatus::Valid
                } else {
                    CacheEntryStatus::Unverified
                };
                if !validate {
                    diagnostic =
                        Some("integrity hashes have not been checked; run `cache validate`".into());
                }
            } else {
                status = CacheEntryStatus::Incompatible;
                diagnostic = Some("entry is valid but targets a different renderer/compiler/runtime/target identity".into());
            }
        }
        Err(error) => {
            diagnostic = Some(format!("{error:#}"));
            if diagnostic
                .as_deref()
                .is_some_and(|message| message.contains("older or unknown schema"))
            {
                status = CacheEntryStatus::Incompatible;
            }
        }
    }
    Ok(Some(CacheEntry {
        id: format!("{store}:{key}"),
        category: "Sono-GCC compiled Watch graph",
        associated_data: format!("Watch graph {}", &key[..12]),
        size_bytes,
        created_unix_ms,
        last_used_unix_ms,
        schema,
        target,
        status,
        diagnostic,
    }))
}

#[cfg(windows)]
fn inspect_cache_payload(directory: &std::path::Path, key: &str) -> Result<(CacheManifest, bool)> {
    use anyhow::Context;
    let manifest = inspect_cache_manifest(directory, key)?;
    let graph_path = directory.join("graph.json");
    let graph_len = std::fs::symlink_metadata(&graph_path).context("graph payload is missing")?;
    if graph_len.len() > MAX_CACHE_PAYLOAD_BYTES || graph_len.len() != manifest.graph_len as u64 {
        bail!("graph payload length does not match manifest");
    }
    let graph_bytes = std::fs::read(&graph_path).context("reading graph payload")?;
    if sha1_hex(&graph_bytes) != manifest.graph_sha1
        || graph_key_from_manifest(&manifest, &graph_bytes) != key
    {
        bail!("graph payload checksum or cache identity does not match");
    }
    let library_path = directory.join(&manifest.library_name);
    let library_info =
        std::fs::symlink_metadata(&library_path).context("compiled library is missing")?;
    if library_info.len() > MAX_CACHE_PAYLOAD_BYTES || library_info.len() != manifest.library_len {
        bail!("compiled library length does not match manifest");
    }
    let library_bytes = std::fs::read(&library_path).context("reading compiled library")?;
    if sha1_hex(&library_bytes) != manifest.library_sha1 {
        bail!("compiled library checksum does not match manifest");
    }
    let metadata_path = directory.join(&manifest.metadata_name);
    let metadata_info =
        std::fs::symlink_metadata(&metadata_path).context("region metadata is missing")?;
    if metadata_info.len() > MAX_CACHE_PAYLOAD_BYTES
        || metadata_info.len() != manifest.metadata_len as u64
    {
        bail!("region metadata length does not match manifest");
    }
    let metadata_bytes = std::fs::read(&metadata_path).context("reading region metadata")?;
    if sha1_hex(&metadata_bytes) != manifest.metadata_sha1 {
        bail!("region metadata checksum does not match manifest");
    }
    let cached_metadata: CachedProgramMetadata =
        serde_json::from_slice(&metadata_bytes).context("parsing region metadata")?;
    let nodes: Vec<EngineNode> =
        serde_json::from_slice(&graph_bytes).context("parsing cached Watch graph")?;
    validate_cached_metadata(&cached_metadata, nodes.len(), &manifest)?;
    let compatible = cache_manifest_is_compatible(&manifest)?;
    Ok((manifest, compatible))
}

#[cfg(windows)]
pub(super) fn inspect_cache_manifest(
    directory: &std::path::Path,
    key: &str,
) -> Result<CacheManifest> {
    use anyhow::Context;
    let manifest_path = directory.join("manifest.json");
    let manifest_info = std::fs::symlink_metadata(&manifest_path).context("manifest is missing")?;
    if !manifest_info.file_type().is_file()
        || manifest_info.file_type().is_symlink()
        || manifest_info.len() > MAX_CACHE_MANIFEST_BYTES
    {
        bail!("cache manifest is not a regular file within the size limit");
    }
    let bytes = std::fs::read(&manifest_path).context("reading cache manifest")?;
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).context("parsing manifest JSON")?;
    let schema = value
        .get("schema")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    if schema != u64::from(CACHE_MANIFEST_SCHEMA) {
        bail!("cache manifest is from an older or unknown schema ({schema})");
    }
    let manifest: CacheManifest =
        serde_json::from_value(value).context("decoding cache manifest")?;
    if manifest.format != CACHE_ENTRY_FORMAT
        || manifest.cache_key != key
        || !is_single_file_name(&manifest.library_name)
        || !manifest.library_name.ends_with(".dll")
        || !is_single_file_name(&manifest.metadata_name)
        || !manifest.metadata_name.ends_with(".json")
        || manifest.graph_len as u64 > MAX_CACHE_PAYLOAD_BYTES
        || manifest.library_len > MAX_CACHE_PAYLOAD_BYTES
        || manifest.metadata_len as u64 > MAX_CACHE_PAYLOAD_BYTES
    {
        bail!("manifest identity, artifact path, or payload size is invalid");
    }
    let required = [
        ("graph.json", manifest.graph_len as u64),
        (&manifest.library_name, manifest.library_len),
        (&manifest.metadata_name, manifest.metadata_len as u64),
    ];
    for (name, expected_len) in required {
        let info = std::fs::symlink_metadata(directory.join(name))
            .with_context(|| format!("required cache payload {name:?} is missing"))?;
        if !info.file_type().is_file()
            || info.file_type().is_symlink()
            || info.len() != expected_len
        {
            bail!("cache payload {name:?} has an unsafe type or mismatched length");
        }
    }
    Ok(manifest)
}

#[cfg(windows)]
fn cache_manifest_is_compatible(manifest: &CacheManifest) -> Result<bool> {
    let (rustc_identity, target) = current_rustc_identity()?;
    Ok(manifest.compiler_backend == COMPILER_BACKEND_VERSION
        && manifest.runtime_abi == COMPILED_RUNTIME_ABI_VERSION
        && manifest.renderer_version == env!("CARGO_PKG_VERSION")
        && manifest.rustc_identity == rustc_identity
        && manifest.target == target
        && manifest.flags == COMPILER_FLAGS_ID)
}

#[cfg(windows)]
pub(super) fn is_single_file_name(name: &str) -> bool {
    let path = std::path::Path::new(name);
    path.file_name().is_some_and(|file| file == name)
        && !name.is_empty()
        && !name.contains(['/', '\\', ':'])
}

#[cfg(windows)]
fn graph_key_from_manifest(manifest: &CacheManifest, graph: &[u8]) -> String {
    let header = format!(
        "{}\0{}\0{}\0{}\0{}\0{}\0",
        manifest.compiler_backend,
        manifest.runtime_abi,
        manifest.renderer_version,
        manifest.flags,
        manifest.target,
        manifest.rustc_identity,
    );
    let mut digest = Sha1::new();
    digest.update(header.as_bytes());
    digest.update(graph);
    hex::encode(digest.finalize())
}

#[cfg(windows)]
pub(super) fn validate_cached_metadata(
    metadata: &CachedProgramMetadata,
    node_count: usize,
    manifest: &CacheManifest,
) -> Result<()> {
    if metadata.schema != 1
        || metadata.graph_sha1 != manifest.graph_sha1
        || metadata.regions.len() != manifest.region_count as usize
        || metadata.regions.is_empty()
        || metadata
            .regions
            .windows(2)
            .any(|pair| pair[0].root >= pair[1].root)
        || metadata.regions.iter().any(|region| {
            region.root >= node_count
                || region.cut_nodes.len() != region.cut_depths.len()
                || region.cut_nodes.iter().any(|&index| index >= node_count)
                || region
                    .cut_depths
                    .iter()
                    .any(|&depth| depth >= MAX_REGION_DEPTH)
                || region.metrics.evaluations == 0
                || region.metrics.evaluations > MAX_REGION_EVALUATIONS
                || region.metrics.compiled_evaluations > region.metrics.evaluations
                || region.metrics.max_depth >= MAX_REGION_DEPTH
                || region.compiled_nodes.is_empty()
                || region
                    .compiled_nodes
                    .iter()
                    .any(|&index| index >= node_count)
                || region.function_counts.iter().any(|(index, count)| {
                    usize::from(*index) >= NATIVE_FUNCTION_COUNT || *count == 0
                })
                || region
                    .function_counts
                    .iter()
                    .map(|(_, count)| count)
                    .sum::<u64>()
                    != region.function_dispatch_count
        })
    {
        bail!("cached region metadata failed structural validation");
    }
    match (metadata.compiled_operations, metadata.eligible_operations) {
        (Some(compiled), Some(eligible))
            if compiled <= eligible && eligible <= node_count as u64 => {}
        (None, None) => {}
        _ => bail!("cached operation summary is invalid"),
    }
    Ok(())
}

#[cfg(windows)]
fn system_time_unix_ms(time: std::time::SystemTime) -> Option<u128> {
    time.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis())
}

#[cfg(windows)]
fn touch_cache_last_used(directory: &std::path::Path) {
    let path = directory.join("last-used");
    if let Ok(file) = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
    {
        let _ =
            file.set_times(std::fs::FileTimes::new().set_modified(std::time::SystemTime::now()));
    }
}

#[cfg(windows)]
pub(super) fn sha1_hex(bytes: &[u8]) -> String {
    hex::encode(Sha1::digest(bytes))
}

#[cfg(windows)]
pub(super) fn cache_identity(nodes: &[EngineNode]) -> Result<CacheIdentity> {
    let identity_started = Instant::now();
    let graph_bytes = serde_json::to_vec(nodes).context("serializing Watch graph identity")?;
    let (rustc_identity, target) = current_rustc_identity()?;
    let identity_header = format!(
        "{COMPILER_BACKEND_VERSION}\0{COMPILED_RUNTIME_ABI_VERSION}\0{}\0{COMPILER_FLAGS_ID}\0{target}\0{rustc_identity}\0",
        env!("CARGO_PKG_VERSION")
    );
    let mut identity_hasher = Sha1::new();
    identity_hasher.update(identity_header.as_bytes());
    identity_hasher.update(&graph_bytes);
    let digest = hex::encode(identity_hasher.finalize());
    let graph_sha1 = sha1_hex(&graph_bytes);
    Ok(CacheIdentity {
        graph_bytes,
        directory: cache_root().join(&digest),
        digest,
        graph_sha1,
        rustc_identity,
        target,
        identity_time: identity_started.elapsed(),
    })
}

#[cfg(windows)]
fn current_rustc_identity() -> Result<(String, String)> {
    use std::{process::Command, sync::OnceLock};
    static IDENTITY: OnceLock<std::result::Result<(String, String), String>> = OnceLock::new();
    IDENTITY
        .get_or_init(|| {
            let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
            let output = crate::export_control::hide_child_window(&mut Command::new(rustc))
                .arg("--version")
                .arg("--verbose")
                .output()
                .map_err(|error| format!("reading rustc identity for Sono-GCC cache: {error}"))?;
            if !output.status.success() {
                return Err(
                    "rustc could not report its version for Sono-GCC cache identity".into(),
                );
            }
            let identity = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            let target = identity
                .lines()
                .find_map(|line| line.strip_prefix("host: "))
                .unwrap_or("unknown-target")
                .to_owned();
            Ok((identity, target))
        })
        .clone()
        .map_err(anyhow::Error::msg)
}

#[cfg(windows)]
pub(super) fn process_cache(
) -> &'static std::sync::Mutex<HashMap<Vec<u8>, std::sync::Arc<SonoGccProgram>>> {
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<Vec<u8>, std::sync::Arc<SonoGccProgram>>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(windows)]
type CompilationGateRegistry =
    std::sync::Mutex<HashMap<Vec<u8>, std::sync::Weak<std::sync::Mutex<()>>>>;

#[cfg(windows)]
pub(super) fn compilation_gate(key: &[u8]) -> Result<std::sync::Arc<std::sync::Mutex<()>>> {
    use std::sync::{Mutex, OnceLock, Weak};
    static GATES: OnceLock<CompilationGateRegistry> = OnceLock::new();

    let mut gates = GATES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| anyhow::anyhow!("Sono-GCC compilation gate map poisoned"))?;
    gates.retain(|_, gate| gate.strong_count() != 0);
    if let Some(gate) = gates.get(key).and_then(Weak::upgrade) {
        return Ok(gate);
    }
    let gate = std::sync::Arc::new(Mutex::new(()));
    gates.insert(key.to_vec(), std::sync::Arc::downgrade(&gate));
    Ok(gate)
}

#[cfg(windows)]
fn hash_json_value(hasher: &mut Sha1, value: &serde_json::Value) {
    if let Some(u) = value.as_u64() {
        hasher.update([3u8]);
        hasher.update(u.to_le_bytes());
    } else if let Some(i) = value.as_i64() {
        hasher.update([4u8]);
        hasher.update(i.to_le_bytes());
    } else if let Some(f) = value.as_f64() {
        hasher.update([5u8]);
        hasher.update(f.to_bits().to_le_bytes());
    } else {
        let s = value.to_string();
        hasher.update([6u8]);
        hasher.update((s.len() as u32).to_le_bytes());
        hasher.update(s.as_bytes());
    }
}

#[cfg(windows)]
fn structural_graph_digest(nodes: &[EngineNode]) -> [u8; 20] {
    let mut hasher = Sha1::new();
    hasher.update(COMPILER_BACKEND_VERSION.as_bytes());
    hasher.update([0u8]);
    hasher.update(COMPILED_RUNTIME_ABI_VERSION.as_bytes());
    hasher.update([0u8]);
    hasher.update(env!("CARGO_PKG_VERSION").as_bytes());
    hasher.update([0u8]);
    hasher.update(COMPILER_FLAGS_ID.as_bytes());
    hasher.update([0u8]);
    hasher.update((nodes.len() as u64).to_le_bytes());
    for node in nodes {
        match node.func.as_deref() {
            Some(func) => {
                hasher.update([1u8]);
                hasher.update((func.len() as u32).to_le_bytes());
                hasher.update(func.as_bytes());
            }
            None => hasher.update([0u8]),
        }
        match node.value.as_ref() {
            Some(value) => {
                hasher.update([2u8]);
                hash_json_value(&mut hasher, value);
            }
            None => hasher.update([0u8]),
        }
        hasher.update((node.args.len() as u32).to_le_bytes());
        for arg in &node.args {
            hash_json_value(&mut hasher, arg);
        }
    }
    hasher.finalize().into()
}

#[cfg(windows)]
fn structural_key_cache() -> &'static std::sync::Mutex<HashMap<[u8; 20], Vec<u8>>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<[u8; 20], Vec<u8>>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

#[cfg(windows)]
pub(super) fn remember_structural_key(nodes: &[EngineNode], cache_key: Vec<u8>) {
    let key = structural_graph_digest(nodes);
    if let Ok(mut map) = structural_key_cache().lock() {
        if map.len() >= 16 && !map.contains_key(&key) {
            if let Some(evicted) = map.keys().next().copied() {
                map.remove(&evicted);
            }
        }
        map.insert(key, cache_key);
    }
}

#[cfg(windows)]
pub(super) fn process_cached_program_by_nodes(
    nodes: &[EngineNode],
) -> Result<Option<(String, std::sync::Arc<SonoGccProgram>)>> {
    let struct_key = structural_graph_digest(nodes);
    let cache_key = {
        let map = structural_key_cache()
            .lock()
            .map_err(|_| anyhow::anyhow!("Sono-GCC structural key cache lock poisoned"))?;
        match map.get(&struct_key) {
            Some(key) => key.clone(),
            None => return Ok(None),
        }
    };
    let program = process_cached_program(&cache_key)?;
    match program {
        Some(program) => {
            let digest = String::from_utf8(cache_key)
                .map_err(|_| anyhow::anyhow!("Sono-GCC cache key was not UTF-8"))?;
            Ok(Some((digest, program)))
        }
        None => {
            if let Ok(mut map) = structural_key_cache().lock() {
                map.remove(&struct_key);
            }
            Ok(None)
        }
    }
}

#[cfg(windows)]
fn process_cached_program(key: &[u8]) -> Result<Option<std::sync::Arc<SonoGccProgram>>> {
    process_cache()
        .lock()
        .map_err(|_| anyhow::anyhow!("Sono-GCC process cache lock poisoned"))
        .map(|entries| entries.get(key).cloned())
}

#[cfg(windows)]
fn insert_process_cache(key: Vec<u8>, program: std::sync::Arc<SonoGccProgram>) -> Result<()> {
    let mut entries = process_cache()
        .lock()
        .map_err(|_| anyhow::anyhow!("Sono-GCC process cache lock poisoned"))?;
    if entries.len() >= 4 && !entries.contains_key(&key) {
        if let Some(evicted) = entries.keys().next().cloned() {
            entries.remove(&evicted);
        }
    }
    entries.insert(key, program);
    Ok(())
}

pub(crate) fn process_cache_info() -> (usize, Option<u64>) {
    #[cfg(windows)]
    {
        let Ok(entries) = process_cache().lock() else {
            return (0, None);
        };
        let bytes = entries.values().fold(0_u64, |total, program| {
            total.saturating_add(
                std::fs::metadata(&program._library.library_path)
                    .map(|metadata| metadata.len())
                    .unwrap_or(0),
            )
        });
        (entries.len(), Some(bytes))
    }
    #[cfg(not(windows))]
    {
        (0, Some(0))
    }
}

/// Drops cached programs that nothing else holds. The CLI calls this before
/// exiting: statics are never dropped, and Windows cannot delete the temporary
/// directory of a library that is still loaded.
pub fn clear_idle_process_cache() -> usize {
    #[cfg(windows)]
    {
        let Ok(mut entries) = process_cache().lock() else {
            return 0;
        };
        let before = entries.len();
        entries.retain(|_, program| std::sync::Arc::strong_count(program) > 1);
        before - entries.len()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

pub(crate) fn evict_process_cache_entry(key: &str) -> Result<bool> {
    #[cfg(windows)]
    {
        let mut cache = process_cache()
            .lock()
            .map_err(|_| anyhow::anyhow!("Sono-GCC process cache lock poisoned"))?;
        let Some(program) = cache.get(key.as_bytes()) else {
            return Ok(false);
        };
        if program._cache_lease.is_some() && std::sync::Arc::strong_count(program) > 1 {
            return Ok(true);
        }
        cache.remove(key.as_bytes());
        Ok(false)
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        Ok(false)
    }
}

#[cfg(windows)]
fn try_disk_cache_lock(
    directory: &std::path::Path,
    key: &str,
) -> Result<crate::cache_manager::EntryLock> {
    let root = directory
        .parent()
        .context("Sono-GCC cache entry has no category directory")?;
    crate::cache_manager::acquire_entry_lock(
        root,
        key,
        crate::cache_manager::EntryLockMode::Exclusive,
    )
    .context("locking Sono-GCC persistent cache entry")
}

#[cfg(windows)]
pub(super) fn cache_manifest_matches(manifest: &CacheManifest, identity: &CacheIdentity) -> bool {
    manifest.format == CACHE_ENTRY_FORMAT
        && manifest.schema == CACHE_MANIFEST_SCHEMA
        && manifest.cache_key == identity.digest
        && manifest.renderer_version == env!("CARGO_PKG_VERSION")
        && manifest.compiler_backend == COMPILER_BACKEND_VERSION
        && manifest.runtime_abi == COMPILED_RUNTIME_ABI_VERSION
        && manifest.rustc_identity == identity.rustc_identity
        && manifest.target == identity.target
        && manifest.flags == COMPILER_FLAGS_ID
        && manifest.graph_sha1 == identity.graph_sha1
        && manifest.graph_len == identity.graph_bytes.len()
        && manifest.library_len > 0
        && is_single_file_name(&manifest.library_name)
        && manifest.library_name.ends_with(".dll")
        && is_single_file_name(&manifest.metadata_name)
        && manifest.metadata_name.ends_with(".json")
}

#[cfg(windows)]
struct DiskCacheLoad {
    program: SonoGccProgram,
    native_load: Duration,
    disk_validation: Duration,
    metadata_reconstruction: Duration,
}

#[cfg(windows)]
fn load_disk_cache(
    nodes: &[EngineNode],
    identity: &CacheIdentity,
) -> Result<Option<DiskCacheLoad>> {
    let disk_validation_started = Instant::now();
    let root = identity
        .directory
        .parent()
        .context("Sono-GCC cache entry has no category directory")?;
    let Some(cache_lease) = crate::cache_manager::entry_lock_if_present(
        root,
        &identity.digest,
        crate::cache_manager::EntryLockMode::Shared,
    )?
    else {
        return Ok(None);
    };
    let dir_info = match std::fs::symlink_metadata(&identity.directory) {
        Ok(info) if info.file_type().is_dir() && !info.file_type().is_symlink() => info,
        _ => return Ok(None),
    };
    let _ = dir_info;
    let manifest_path = identity.directory.join("manifest.json");
    let graph_path = identity.directory.join("graph.json");
    let manifest_info = match std::fs::symlink_metadata(&manifest_path) {
        Ok(info) if info.file_type().is_file() && !info.file_type().is_symlink() => info,
        _ => return Ok(None),
    };
    if manifest_info.len() > MAX_CACHE_MANIFEST_BYTES {
        return Ok(None);
    }
    let Ok(manifest_bytes) = std::fs::read(&manifest_path) else {
        return Ok(None);
    };
    if manifest_bytes.len() as u64 > MAX_CACHE_MANIFEST_BYTES {
        return Ok(None);
    }
    let Ok(manifest) = serde_json::from_slice::<CacheManifest>(&manifest_bytes) else {
        return Ok(None);
    };
    if !cache_manifest_matches(&manifest, identity) {
        return Ok(None);
    }
    let graph_meta = match std::fs::symlink_metadata(&graph_path) {
        Ok(meta) if meta.file_type().is_file() && !meta.file_type().is_symlink() => meta,
        _ => return Ok(None),
    };
    if graph_meta.len() > MAX_CACHE_PAYLOAD_BYTES
        || graph_meta.len() != identity.graph_bytes.len() as u64
        || std::fs::read(&graph_path).ok().as_deref() != Some(identity.graph_bytes.as_slice())
    {
        return Ok(None);
    }
    let library_path = identity.directory.join(&manifest.library_name);
    let library_meta = match std::fs::symlink_metadata(&library_path) {
        Ok(meta) if meta.file_type().is_file() && !meta.file_type().is_symlink() => meta,
        _ => return Ok(None),
    };
    if library_meta.len() > MAX_CACHE_PAYLOAD_BYTES || library_meta.len() != manifest.library_len {
        return Ok(None);
    }
    let Ok(library_bytes) = std::fs::read(&library_path) else {
        return Ok(None);
    };
    if sha1_hex(&library_bytes) != manifest.library_sha1 {
        return Ok(None);
    }
    let metadata_path = identity.directory.join(&manifest.metadata_name);
    let metadata_meta = match std::fs::symlink_metadata(&metadata_path) {
        Ok(meta) if meta.file_type().is_file() && !meta.file_type().is_symlink() => meta,
        _ => return Ok(None),
    };
    if metadata_meta.len() > MAX_CACHE_PAYLOAD_BYTES
        || metadata_meta.len() != manifest.metadata_len as u64
    {
        return Ok(None);
    }
    let Ok(metadata_bytes) = std::fs::read(&metadata_path) else {
        return Ok(None);
    };
    if metadata_bytes.len() != manifest.metadata_len
        || sha1_hex(&metadata_bytes) != manifest.metadata_sha1
    {
        return Ok(None);
    }
    let disk_validation = disk_validation_started.elapsed();
    let metadata_started = Instant::now();
    let Ok(metadata) = serde_json::from_slice::<CachedProgramMetadata>(&metadata_bytes) else {
        return Ok(None);
    };
    if validate_cached_metadata(&metadata, nodes.len(), &manifest).is_err() {
        return Ok(None);
    }
    let cached_operation_counts = metadata
        .compiled_operations
        .zip(metadata.eligible_operations);
    let units = metadata
        .regions
        .into_iter()
        .map(|region| CompileUnit {
            root: region.root,
            expression: String::new(),
            cut_nodes: region.cut_nodes,
            cut_depths: region.cut_depths,
            metrics: region.metrics,
            function_counts: region.function_counts,
            function_dispatch_count: region.function_dispatch_count,
            compiled_nodes: region.compiled_nodes,
        })
        .collect::<Vec<_>>();
    let metadata_reconstruction = metadata_started.elapsed();
    if units.is_empty() || units.len() != manifest.region_count as usize {
        return Ok(None);
    }
    match load_windows_library(
        nodes.len(),
        units,
        &library_path,
        &identity.directory,
        false,
    ) {
        Ok((mut program, native_load)) => {
            program._cache_lease = Some(cache_lease);
            touch_cache_last_used(&identity.directory);
            if let Some(counts) = cached_operation_counts {
                let _ = program.operation_counts.set(counts);
            }
            Ok(Some(DiskCacheLoad {
                program,
                native_load,
                disk_validation,
                metadata_reconstruction,
            }))
        }
        Err(_) => Ok(None),
    }
}

#[cfg(windows)]
fn persist_disk_cache(
    program: &SonoGccProgram,
    identity: &CacheIdentity,
    compile_time: Duration,
) -> Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);

    if identity.graph_bytes.len() as u64 > MAX_CACHE_PAYLOAD_BYTES {
        bail!("serialized Watch graph exceeds the persistent cache payload limit");
    }
    let temp_id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let source_library = &program._library.library_path;
    let library_info =
        std::fs::symlink_metadata(source_library).context("inspecting generated Sono-GCC DLL")?;
    if !library_info.file_type().is_file()
        || library_info.file_type().is_symlink()
        || library_info.len() > MAX_CACHE_PAYLOAD_BYTES
    {
        bail!("generated Sono-GCC DLL exceeds the persistent cache payload limit or has an unsafe type");
    }
    let library_bytes = std::fs::read(source_library).context("reading generated Sono-GCC DLL")?;
    if library_bytes.len() as u64 != library_info.len() {
        bail!("generated Sono-GCC DLL changed while preparing its cache entry");
    }
    let library_sha1 = sha1_hex(&library_bytes);
    let library_name = format!("program-{library_sha1}.dll");
    std::fs::create_dir_all(&identity.directory).context("creating persistent GCC cache entry")?;
    match std::fs::symlink_metadata(&identity.directory) {
        Ok(metadata) if metadata.file_type().is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => bail!(
            "refusing to write through non-directory cache entry {}",
            identity.directory.display()
        ),
        Err(error) => return Err(error).context("validating Sono-GCC cache entry directory"),
    }
    // Remove the commit marker first. Every payload is written to a same-volume
    // temporary file and renamed into place; manifest.json is published last.
    // A crash at any earlier point leaves a miss, never a valid half-entry.
    let manifest_path = identity.directory.join("manifest.json");
    match std::fs::remove_file(&manifest_path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).context("invalidating prior GCC cache manifest"),
    }
    cleanup_known_cache_payloads(&identity.directory)?;

    let region_entries = program.regions.iter().collect::<Vec<_>>();
    let cached_metadata = CachedProgramMetadata {
        schema: 1,
        graph_sha1: identity.graph_sha1.clone(),
        compiled_operations: Some(
            program
                .operation_counts
                .get()
                .context("Sono-GCC operation summary was not computed before cache write")?
                .0,
        ),
        eligible_operations: Some(
            program
                .operation_counts
                .get()
                .context("Sono-GCC operation summary was not computed before cache write")?
                .1,
        ),
        regions: region_entries
            .into_iter()
            .map(|region| CachedRegionMetadata {
                root: region.root,
                cut_nodes: region.cut_nodes.clone(),
                cut_depths: region.cut_depths.clone(),
                metrics: region.metrics,
                function_counts: region.function_counts.clone(),
                function_dispatch_count: region.function_dispatch_count,
                compiled_nodes: region.compiled_nodes.clone(),
            })
            .collect(),
    };
    let metadata_bytes = serde_json::to_vec(&cached_metadata)
        .context("serializing Sono-GCC cached region metadata")?;
    if metadata_bytes.len() as u64 > MAX_CACHE_PAYLOAD_BYTES {
        bail!("Sono-GCC region metadata exceeds the persistent cache payload limit");
    }
    let metadata_sha1 = sha1_hex(&metadata_bytes);
    let metadata_name = "regions.json".to_owned();
    atomic_cache_file(&identity.directory, &library_name, &library_bytes, temp_id)?;
    atomic_cache_file(
        &identity.directory,
        "graph.json",
        &identity.graph_bytes,
        temp_id,
    )?;
    atomic_cache_file(
        &identity.directory,
        &metadata_name,
        &metadata_bytes,
        temp_id,
    )?;

    let manifest = CacheManifest {
        format: CACHE_ENTRY_FORMAT.to_owned(),
        schema: CACHE_MANIFEST_SCHEMA,
        cache_key: identity.digest.clone(),
        renderer_version: env!("CARGO_PKG_VERSION").to_owned(),
        created_unix_ms: crate::cache_manager::now_unix_ms(),
        compiler_backend: COMPILER_BACKEND_VERSION.to_owned(),
        runtime_abi: COMPILED_RUNTIME_ABI_VERSION.to_owned(),
        rustc_identity: identity.rustc_identity.clone(),
        target: identity.target.clone(),
        flags: COMPILER_FLAGS_ID.to_owned(),
        graph_sha1: identity.graph_sha1.clone(),
        graph_len: identity.graph_bytes.len(),
        library_name,
        library_sha1,
        library_len: library_bytes.len() as u64,
        metadata_name,
        metadata_sha1,
        metadata_len: metadata_bytes.len(),
        region_count: program.regions.len() as u64,
        original_compile_ms: compile_time.as_millis(),
    };
    let manifest_bytes = serde_json::to_vec(&manifest).context("serializing GCC cache manifest")?;
    atomic_cache_file(
        &identity.directory,
        "manifest.json",
        &manifest_bytes,
        temp_id,
    )?;
    Ok(())
}

#[cfg(windows)]
pub(super) fn atomic_cache_file(
    directory: &std::path::Path,
    name: &str,
    bytes: &[u8],
    temp_id: u64,
) -> Result<()> {
    use std::io::Write;
    let temp = directory.join(format!(".{name}.{}-{temp_id}.tmp", std::process::id()));
    let final_path = directory.join(name);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .with_context(|| format!("creating temporary cache artifact {}", temp.display()))?;
    file.write_all(bytes)
        .with_context(|| format!("writing temporary cache artifact {}", temp.display()))?;
    file.sync_all()
        .with_context(|| format!("flushing temporary cache artifact {}", temp.display()))?;
    drop(file);
    std::fs::rename(&temp, &final_path).with_context(|| {
        format!(
            "atomically publishing cache artifact {}",
            final_path.display()
        )
    })
}

#[cfg(windows)]
pub(super) fn cleanup_known_cache_payloads(directory: &std::path::Path) -> Result<()> {
    for item in std::fs::read_dir(directory)
        .with_context(|| format!("cleaning cache entry {}", directory.display()))?
    {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        let known = name == "graph.json"
            || name == "regions.json"
            || name == "last-used"
            || name == "compile.lock"
            || (name.starts_with("program-") && name.ends_with(".dll"))
            || (name.starts_with('.') && name.ends_with(".tmp"));
        if !known {
            continue;
        }
        let kind = item.file_type()?;
        if kind.is_symlink() {
            bail!(
                "refusing to rewrite cache entry containing a symlink at {}",
                item.path().display()
            );
        } else if kind.is_file() {
            std::fs::remove_file(item.path())
                .with_context(|| format!("removing old cache payload {}", item.path().display()))?;
        } else {
            bail!(
                "refusing to rewrite cache entry with unexpected payload {}",
                item.path().display()
            );
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn compile_cached_windows<F>(
    nodes: &[EngineNode],
    on_compile_start: F,
) -> Result<SonoGccCompileResult>
where
    F: FnOnce(),
{
    let lookup_started = Instant::now();
    if let Some((digest, program)) = process_cached_program_by_nodes(nodes)? {
        if program._cache_lease.is_some() {
            touch_cache_last_used(&program._library.directory);
        }
        let timings = CompileTimings {
            cache_lookup: lookup_started.elapsed(),
            graph_identity: lookup_started.elapsed(),
            ..CompileTimings::default()
        };
        return Ok(compile_result(
            program,
            digest,
            CacheHit::Process,
            timings,
            nodes,
        ));
    }
    let mut identity = cache_identity(nodes)?;
    let cache_key = identity.digest.as_bytes().to_vec();

    if let Some(program) = process_cached_program(&cache_key)? {
        remember_structural_key(nodes, cache_key);
        if program._cache_lease.is_some() {
            touch_cache_last_used(&program._library.directory);
        }
        let timings = CompileTimings {
            cache_lookup: lookup_started.elapsed(),
            graph_identity: identity.identity_time,
            ..CompileTimings::default()
        };
        return Ok(compile_result(
            program,
            identity.digest,
            CacheHit::Process,
            timings,
            nodes,
        ));
    }

    // Serialize same-process cold requests even when neither persistent store
    // is writable. The weak registry retains only currently active identities.
    let gate = compilation_gate(&cache_key)?;
    let _gate_guard = gate
        .lock()
        .map_err(|_| anyhow::anyhow!("Sono-GCC per-graph compilation gate poisoned"))?;
    if let Some(program) = process_cached_program(&cache_key)? {
        if program._cache_lease.is_some() {
            touch_cache_last_used(&program._library.directory);
        }
        return Ok(compile_result(
            program,
            identity.digest,
            CacheHit::Process,
            CompileTimings {
                cache_lookup: lookup_started.elapsed(),
                graph_identity: identity.identity_time,
                ..CompileTimings::default()
            },
            nodes,
        ));
    }

    if let Some(cache) = load_disk_cache(nodes, &identity)? {
        let DiskCacheLoad {
            program,
            native_load,
            disk_validation,
            metadata_reconstruction,
        } = cache;
        let program = std::sync::Arc::new(program);
        insert_process_cache(cache_key, program.clone())?;
        let timings = CompileTimings {
            cache_lookup: lookup_started.elapsed().saturating_sub(native_load),
            native_load,
            graph_identity: identity.identity_time,
            disk_validation,
            metadata_reconstruction,
            ..CompileTimings::default()
        };
        return Ok(compile_result(
            program,
            identity.digest,
            CacheHit::Persistent,
            timings,
            nodes,
        ));
    }

    let mut disk_lock = match try_disk_cache_lock(&identity.directory, &identity.digest) {
        Ok(lock) => Some(lock),
        Err(primary_error) => {
            identity.directory = fallback_cache_root().join(&identity.digest);
            match try_disk_cache_lock(&identity.directory, &identity.digest) {
                Ok(lock) => Some(lock),
                Err(fallback_error) => {
                    eprintln!(
                        "Sono-GCC persistent cache unavailable ({}; {}); compilation remains process-local",
                        primary_error, fallback_error
                    );
                    None
                }
            }
        }
    };
    // Requests for the same key wait on the per-entry OS lock. After waiting,
    // recheck the process cache and the persistent payload before compiling.
    for _ in 0..3 {
        if let Some(program) = process_cached_program(&cache_key)? {
            if program._cache_lease.is_some() {
                touch_cache_last_used(&program._library.directory);
            }
            return Ok(compile_result(
                program,
                identity.digest,
                CacheHit::Process,
                CompileTimings {
                    cache_lookup: lookup_started.elapsed(),
                    graph_identity: identity.identity_time,
                    ..CompileTimings::default()
                },
                nodes,
            ));
        }
        let persisted_valid = inspect_cache_payload(&identity.directory, &identity.digest)
            .is_ok_and(|(_, compatible)| compatible);
        if !persisted_valid || disk_lock.is_none() {
            break;
        }
        disk_lock.take().unwrap().unlock()?;
        if let Some(cache) = load_disk_cache(nodes, &identity)? {
            let DiskCacheLoad {
                program,
                native_load,
                disk_validation,
                metadata_reconstruction,
            } = cache;
            let program = std::sync::Arc::new(program);
            insert_process_cache(cache_key.clone(), program.clone())?;
            let timings = CompileTimings {
                cache_lookup: lookup_started.elapsed().saturating_sub(native_load),
                native_load,
                graph_identity: identity.identity_time,
                disk_validation,
                metadata_reconstruction,
                ..CompileTimings::default()
            };
            return Ok(compile_result(
                program,
                identity.digest,
                CacheHit::Persistent,
                timings,
                nodes,
            ));
        }
        disk_lock = Some(try_disk_cache_lock(&identity.directory, &identity.digest)?);
    }

    on_compile_start();
    let compile_started = Instant::now();
    let (compiled, total, region_codegen, rustc_compile) = SonoGccProgram::compile(nodes)?;
    let native_load = compiled.native_load_time();
    let compilation = total.saturating_sub(native_load);
    let operation_summary_started = Instant::now();
    let _ = compiled.operation_counts(nodes);
    let operation_summary = operation_summary_started.elapsed();
    let cache_write_started = Instant::now();
    let cache_write_result = if disk_lock.is_some() {
        persist_disk_cache(&compiled, &identity, compilation)
    } else {
        Err(anyhow::anyhow!(
            "persistent cache is not writable; this program remains cached only in process"
        ))
    };
    let cache_write = cache_write_started.elapsed();
    let program = std::sync::Arc::new(compiled);
    insert_process_cache(cache_key, program.clone())?;
    let timings = CompileTimings {
        cache_lookup: lookup_started
            .elapsed()
            .saturating_sub(compile_started.elapsed()),
        compilation,
        region_codegen,
        rustc_compile,
        native_load,
        cache_write,
        graph_identity: identity.identity_time,
        ..CompileTimings::default()
    };
    let mut result = compile_result(program, identity.digest, CacheHit::None, timings, nodes);
    result.timings.operation_summary += operation_summary;
    result.cache_write_error = cache_write_result.err().map(|error| format!("{error:#}"));
    Ok(result)
}

#[cfg(windows)]
pub(super) fn compile_result(
    program: std::sync::Arc<SonoGccProgram>,
    cache_key: String,
    cache_hit: CacheHit,
    mut timings: CompileTimings,
    nodes: &[EngineNode],
) -> SonoGccCompileResult {
    let summary_started = Instant::now();
    let (compiled_operations, eligible_operations) = program.operation_counts(nodes);
    timings.operation_summary = summary_started.elapsed();
    SonoGccCompileResult {
        program,
        cache_key,
        cache_hit,
        timings,
        graph_nodes: nodes.len(),
        compiled_operations,
        eligible_operations,
        cache_write_error: None,
    }
}
