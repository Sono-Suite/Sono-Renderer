//! Unified Sonolus chart source detection, API models, URL helpers, and
//! metadata mapping.
//!
//! Ported from `Sono-Overlay/pkg/sonolus/http.go` and
//! `Sono-Overlay/pkg/sono-overlay/chart.go` (`AGPL-3.0`). This module is pure
//! data and `wasm32`-compatible: it performs no network or filesystem I/O.

use crate::chart_presentation::ChartMetadataOverrides;
#[cfg(not(target_arch = "wasm32"))]
use crate::export_control::ExportControl;
use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

/// Operational status of a known Sonolus chart server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ServerStatus {
    Active,
    Discontinued,
    Beta,
}

/// Resolved source metadata for a Sonolus chart identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartSource {
    pub id: String,
    pub name: String,
    pub color_hex: String,
    pub host: String,
    pub status: ServerStatus,
}

/// Detect the Sonolus chart source from a chart ID prefix and optional instance
/// selector (used by `chcy-` for Chart Cyanvas mirrors/custom hosts).
pub fn detect_chart_source(chart_id: &str, chart_instance: Option<&str>) -> Option<ChartSource> {
    if chart_id.starts_with("sekai-best-") {
        return Some(ChartSource {
            id: "sekai_best".to_owned(),
            name: "Sekai Best".to_owned(),
            color_hex: "#4C6EF5".to_owned(),
            host: "sonolus.sekai.best".to_owned(),
            status: ServerStatus::Active,
        });
    }
    if chart_id.starts_with("chcy-") {
        let host = match chart_instance.map(str::trim).filter(|s| !s.is_empty()) {
            None | Some("0") => "cc.milkbun.org".to_owned(),
            Some("1") => "chart-cyanvas.com".to_owned(),
            Some(custom) => custom
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_end_matches('/')
                .to_owned(),
        };
        return Some(ChartSource {
            id: "chart_cyanvas".to_owned(),
            name: "Chart Cyanvas".to_owned(),
            color_hex: "#3BC9DB".to_owned(),
            host,
            status: ServerStatus::Active,
        });
    }
    if chart_id.starts_with("ptlv-") {
        return Some(ChartSource {
            id: "potato_leaves".to_owned(),
            name: "Potato Leaves".to_owned(),
            color_hex: "#F59F00".to_owned(),
            host: "ptlv.milkbun.org".to_owned(),
            status: ServerStatus::Active,
        });
    }
    if chart_id.starts_with("utsk-") {
        return Some(ChartSource {
            id: "untitled_sekai".to_owned(),
            name: "Untitled Sekai".to_owned(),
            color_hex: "#868E96".to_owned(),
            host: "us.pim4n-net.com".to_owned(),
            status: ServerStatus::Discontinued,
        });
    }
    if chart_id.starts_with("UnCh-") {
        return Some(ChartSource {
            id: "untitledcharts".to_owned(),
            name: "UntitledCharts".to_owned(),
            color_hex: "#7950F2".to_owned(),
            host: "untitledcharts.com".to_owned(),
            status: ServerStatus::Active,
        });
    }
    if chart_id.starts_with("coconut-horizon-") {
        return Some(ChartSource {
            id: "horizon".to_owned(),
            name: "Sonolus Horizon".to_owned(),
            color_hex: "#20C997".to_owned(),
            host: "coconut.sonolus.com/horizon".to_owned(),
            status: ServerStatus::Beta,
        });
    }
    if chart_id.starts_with("sss-") {
        return Some(ChartSource {
            id: "sbuga".to_owned(),
            name: "Sbuga".to_owned(),
            color_hex: "#FA5252".to_owned(),
            host: "sonolus.sbuga.com".to_owned(),
            status: ServerStatus::Active,
        });
    }
    if chart_id.starts_with("local-") {
        return Some(ChartSource {
            id: "local_server".to_owned(),
            name: "Sono-Server".to_owned(),
            color_hex: "#40C057".to_owned(),
            host: "localhost:39039".to_owned(),
            status: ServerStatus::Beta,
        });
    }
    if chart_id.starts_with("coconut-next-sekai-") {
        return Some(ChartSource {
            id: "next_sekai".to_owned(),
            name: "Next SEKAI".to_owned(),
            color_hex: "#339AF0".to_owned(),
            host: "coconut.sonolus.com/next-sekai".to_owned(),
            status: ServerStatus::Active,
        });
    }
    None
}

/// Parse either a prefixed Sonolus chart ID (e.g. `sekai-best-123`) or a full
/// Sonolus level URL (e.g. `https://sono.nexint.ca/levels/Signal` or
/// `https://sono.nexint.ca/sonolus/levels/Signal`) into `(ChartSource, level_name)`.
pub fn parse_chart_reference(
    input: &str,
    chart_instance: Option<&str>,
) -> Option<(ChartSource, String)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    // URL schemes are case-insensitive (RFC 3986 section 3.1).
    let has_scheme = |scheme: &str| {
        trimmed
            .get(..scheme.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
    };
    let (is_http, rest) = if has_scheme("https://") {
        (false, &trimmed["https://".len()..])
    } else if has_scheme("http://") {
        (true, &trimmed["http://".len()..])
    } else {
        let source = detect_chart_source(trimmed, chart_instance)?;
        return Some((source, trimmed.to_owned()));
    };
    let rest = rest.split(['?', '#']).next()?.trim_end_matches('/');
    let (host, path) = rest.split_once('/')?;
    if host.is_empty() {
        return None;
    }
    // Level URLs are `{server}/{base}/sonolus/levels/{name}`. The base path (for
    // example `next-sekai` on `coconut.sonolus.com`) is optional and is kept as
    // part of the host, the same convention `detect_chart_source` uses, so
    // `level_info_url` and `download_chart_bundle` build URLs under it.
    // The level name is the last segment, directly after a `levels` segment.
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let count = segments.len();
    if count < 2 || segments[count - 2] != "levels" {
        return None;
    }
    let level_name = segments[count - 1].trim();
    if level_name.is_empty() {
        return None;
    }
    let mut base: Vec<&str> = segments[..count - 2].to_vec();
    if base.last() == Some(&"sonolus") {
        base.pop();
    }
    let full_host = if base.is_empty() {
        host.to_owned()
    } else {
        format!("{host}/{}", base.join("/"))
    };
    let id = if is_http {
        "local_server"
    } else {
        "custom_server"
    };
    Some((
        ChartSource {
            id: id.to_owned(),
            name: full_host.clone(),
            color_hex: "#339AF0".to_owned(),
            host: full_host,
            status: ServerStatus::Active,
        },
        level_name.to_owned(),
    ))
}

/// Sonolus Resource Locator (`hash` + `url`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Srl {
    pub url: String,
    pub hash: String,
}

/// Wrapper for Sonolus `use*` fields (`useDefault` + optional `item`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UseItem<T> {
    pub use_default: bool,
    pub item: Option<T>,
}

/// Minimal Sonolus `BackgroundItem` info returned inside `LevelInfo`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BackgroundInfo {
    pub name: String,
    pub title: String,
    pub subtitle: String,
    pub author: String,
    pub thumbnail: Srl,
    pub data: Srl,
    pub image: Srl,
    pub configuration: Srl,
}

/// Minimal Sonolus `EngineItem` info returned inside `LevelInfo`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EngineInfo {
    pub name: String,
    pub title: String,
    pub subtitle: String,
    pub author: String,
    pub version: i32,
}

/// Sonolus item tag entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TagInfo {
    pub title: String,
    pub icon: Option<String>,
}

/// Sonolus `LevelItem` API payload (`pkg/sonolus/http.go`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LevelInfo {
    pub name: String,
    pub title: String,
    pub artists: String,
    pub author: String,
    pub version: i32,
    pub rating: i32,
    pub cover: Srl,
    pub bgm: Srl,
    pub data: Srl,
    pub preview: Srl,
    pub use_background: UseItem<BackgroundInfo>,
    pub engine: EngineInfo,
    pub tags: Vec<TagInfo>,
}

/// Envelope returned by `/sonolus/{type}/{itemName}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct InfoResponse<T> {
    pub item: T,
}

/// Join a Sonolus base URL and resource path. Absolute `http://`/`https://`
/// paths pass through unchanged.
pub fn join_sonolus_url(base: &str, path: &str) -> String {
    let trimmed_path = path.trim();
    if trimmed_path.starts_with("http://") || trimmed_path.starts_with("https://") {
        return trimmed_path.to_owned();
    }
    let trimmed_base = base.trim().trim_end_matches('/');
    if trimmed_path.is_empty() {
        return trimmed_base.to_owned();
    }
    let rel = trimmed_path.trim_start_matches('/');
    if trimmed_base.is_empty() {
        format!("/{rel}")
    } else {
        format!("{trimmed_base}/{rel}")
    }
}

/// Build the Sonolus level info URL for a resolved [`ChartSource`].
/// Uses `http://` for `local_server` and `https://` for all remote sources.
pub fn level_info_url(source: &ChartSource, chart_id: &str) -> String {
    let scheme = if source.id == "local_server" {
        "http"
    } else {
        "https"
    };
    let host = source.host.trim_end_matches('/');
    format!("{scheme}://{host}/sonolus/levels/{chart_id}")
}

/// Map resolved [`LevelInfo`] fields into [`ChartMetadataOverrides`] so chart
/// presentation intro/results screens reuse already-acquired metadata without
/// performing duplicate downloads.
pub fn to_metadata_overrides(info: &LevelInfo) -> ChartMetadataOverrides {
    let non_empty = |value: &str| {
        let trimmed = value.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    };
    ChartMetadataOverrides {
        title: non_empty(&info.title),
        artists: non_empty(&info.artists),
        author: non_empty(&info.author),
        difficulty: info.tags.iter().find_map(|tag| non_empty(&tag.title)),
        level: (info.rating > 0).then(|| info.rating.to_string()),
        subtitle: None,
        cover_path: None,
    }
}

/// Notes for a chart's engine and background. Neither is downloaded (an engine is
/// a whole package of its own), so the user is told when the chart asks for one
/// that may differ from what the renderer uses.
pub fn engine_and_background_warnings(info: &LevelInfo) -> Vec<String> {
    let mut warnings = Vec::new();
    let engine_name = info.engine.name.trim();
    if !engine_name.is_empty() {
        warnings.push(format!(
            "This chart asks for the engine '{engine_name}' (version {}). The engine is not downloaded; the configured engine is used and may differ.",
            info.engine.version
        ));
    }
    if !info.use_background.use_default {
        if let Some(background) = info.use_background.item.as_ref() {
            let name = background.name.trim();
            let label = if name.is_empty() { "custom" } else { name };
            warnings.push(format!(
                "This chart uses the background '{label}', which is not downloaded. The renderer's own background is used and may differ."
            ));
        }
    }
    warnings
}

#[cfg(not(target_arch = "wasm32"))]
pub const MAX_INFO_JSON_BYTES: u64 = 4 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
pub const MAX_LEVEL_DATA_BYTES: u64 = 64 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
pub const MAX_AUDIO_BYTES: u64 = 64 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
pub const MAX_COVER_BYTES: u64 = 16 * 1024 * 1024;

/// Local paths produced by [`download_chart_bundle`].
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcquiredChartPaths {
    pub level_data_path: PathBuf,
    pub bgm_path: Option<PathBuf>,
    pub cover_path: Option<PathBuf>,
    pub info_json_path: PathBuf,
    /// Human-readable notes about the acquired chart that the user should see,
    /// such as a preview clip standing in for the music or an engine mismatch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Bundle file names written by [`download_chart_bundle`]. Only these files are
/// ever removed from a chart's destination directory.
#[cfg(not(target_arch = "wasm32"))]
const BUNDLE_FILE_NAMES: [&str; 4] = ["level.data", "bgm.mp3", "cover.png", "info.json"];

/// Remove the files a previous acquisition left in `dest_dir`, so a new chart
/// never keeps the previous chart's music, cover or details. Only the four
/// bundle file names are touched; a missing file is not an error.
#[cfg(not(target_arch = "wasm32"))]
pub fn clear_chart_bundle_files(dest_dir: &Path) -> anyhow::Result<()> {
    use anyhow::Context;
    for name in BUNDLE_FILE_NAMES {
        let path = dest_dir.join(name);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(err).with_context(|| format!("removing stale {}", path.display()));
            }
        }
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn validate_http_url(url: &str) -> anyhow::Result<()> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        anyhow::bail!("chart acquisition URL must not be empty");
    }
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        anyhow::bail!("chart acquisition only supports http:// or https:// URLs: {trimmed}");
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn verify_sha1_if_present(bytes: &[u8], expected_hash: &str, label: &str) -> anyhow::Result<()> {
    use sha1::{Digest, Sha1};
    let expected = expected_hash.trim();
    if expected.is_empty() {
        return Ok(());
    }
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    let actual = hex::encode(hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected) {
        anyhow::bail!("{label} SHA-1 mismatch: expected {expected}, got {actual}");
    }
    Ok(())
}

/// Download one URL with the system `curl`. The child runs under `control`: a
/// cancel kills it, and on Windows it gets no console window.
#[cfg(not(target_arch = "wasm32"))]
fn download_bytes_curl(
    url: &str,
    max_bytes: u64,
    timeout_secs: u64,
    control: &ExportControl,
) -> anyhow::Result<Vec<u8>> {
    use anyhow::Context;
    validate_http_url(url)?;
    control.check()?;
    let timeout = timeout_secs.max(1).to_string();
    let mut command = std::process::Command::new("curl");
    command
        .args([
            "--disable",
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--proto",
            "=http,https",
            "--connect-timeout",
            "15",
            "--max-time",
        ])
        .arg(&timeout)
        .args(["--max-filesize"])
        .arg(max_bytes.to_string())
        .arg(url.trim());
    crate::export_control::hide_child_window(&mut command);
    let output = control
        .output(&mut command)
        .with_context(|| format!("running system curl for {url}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("HTTP request to {url} failed: {}", stderr.trim());
    }
    if output.stdout.len() as u64 > max_bytes {
        anyhow::bail!("HTTP response from {url} exceeded {max_bytes} bytes");
    }
    Ok(output.stdout)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_atomic(dest: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    use anyhow::Context;
    use std::io::Write;
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .with_context(|| format!("creating directory {}", parent.display()))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("creating temporary file in {}", parent.display()))?;
    temp.write_all(bytes)
        .with_context(|| format!("writing temporary file for {}", dest.display()))?;
    temp.as_file()
        .sync_all()
        .with_context(|| format!("flushing temporary file for {}", dest.display()))?;
    temp.persist(dest)
        .map_err(|err| anyhow::anyhow!("persisting {}: {}", dest.display(), err.error))?;
    Ok(())
}

/// Fetch and parse a Sonolus [`LevelInfo`] document from an explicit HTTP(S) URL.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_level_info_from_url(
    url: &str,
    timeout_secs: u64,
    control: &ExportControl,
) -> anyhow::Result<LevelInfo> {
    use anyhow::Context;
    let bytes = download_bytes_curl(url, MAX_INFO_JSON_BYTES, timeout_secs, control)?;
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).with_context(|| format!("decoding JSON from {url}"))?;
    if value.get("item").is_some() {
        let envelope: InfoResponse<LevelInfo> = serde_json::from_value(value)
            .with_context(|| format!("decoding InfoResponse<LevelInfo> from {url}"))?;
        Ok(envelope.item)
    } else {
        serde_json::from_value(value).with_context(|| format!("decoding LevelInfo from {url}"))
    }
}

/// Fetch a Sonolus [`LevelInfo`] document from a resolved [`ChartSource`].
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_level_info(
    source: &ChartSource,
    chart_id: &str,
    timeout_secs: u64,
    control: &ExportControl,
) -> anyhow::Result<LevelInfo> {
    let url = level_info_url(source, chart_id);
    fetch_level_info_from_url(&url, timeout_secs, control)
}

/// Download a chart's level data, optional BGM preview, optional cover image,
/// and serialized `info.json` into `dest_dir` with atomic temp-file writes and
/// SHA-1 verification when `Srl.hash` is provided.
///
/// Stale bundle files from an earlier chart in `dest_dir` are removed first, so
/// the result never mixes files from two charts. Progress lines go to
/// `control.log`; a cancel stops the active download and returns `Cancelled`.
/// Notes for the user are returned in [`AcquiredChartPaths::warnings`].
#[cfg(not(target_arch = "wasm32"))]
pub fn download_chart_bundle(
    source: &ChartSource,
    info: &LevelInfo,
    dest_dir: &Path,
    timeout_secs: u64,
    control: &ExportControl,
) -> anyhow::Result<AcquiredChartPaths> {
    let scheme = if source.id == "local_server" {
        "http"
    } else {
        "https"
    };
    let base = format!("{scheme}://{}", source.host.trim_end_matches('/'));
    clear_chart_bundle_files(dest_dir)?;
    let mut warnings = Vec::new();

    control.log("Downloading level data…");
    let data_url = join_sonolus_url(&base, &info.data.url);
    validate_http_url(&data_url)?;
    let data_bytes = download_bytes_curl(&data_url, MAX_LEVEL_DATA_BYTES, timeout_secs, control)?;
    verify_sha1_if_present(&data_bytes, &info.data.hash, "level data")?;
    let level_data_path = dest_dir.join("level.data");
    write_atomic(&level_data_path, &data_bytes)?;

    let audio_srl = if !info.bgm.url.trim().is_empty() {
        Some((&info.bgm, "level BGM audio"))
    } else if !info.preview.url.trim().is_empty() {
        warnings.push(
            "This chart has no full music track. The preview clip is used as the music instead."
                .to_owned(),
        );
        Some((&info.preview, "level preview audio"))
    } else {
        None
    };
    let bgm_path = if let Some((srl, label)) = audio_srl {
        control.log(format!("Downloading {label}…"));
        let url = join_sonolus_url(&base, &srl.url);
        validate_http_url(&url)?;
        let bytes = download_bytes_curl(&url, MAX_AUDIO_BYTES, timeout_secs, control)?;
        verify_sha1_if_present(&bytes, &srl.hash, label)?;
        let path = dest_dir.join("bgm.mp3");
        write_atomic(&path, &bytes)?;
        Some(path)
    } else {
        None
    };

    let cover_path = if !info.cover.url.trim().is_empty() {
        control.log("Downloading cover…");
        let url = join_sonolus_url(&base, &info.cover.url);
        validate_http_url(&url)?;
        let bytes = download_bytes_curl(&url, MAX_COVER_BYTES, timeout_secs, control)?;
        verify_sha1_if_present(&bytes, &info.cover.hash, "level cover")?;
        let path = dest_dir.join("cover.png");
        write_atomic(&path, &bytes)?;
        Some(path)
    } else {
        None
    };

    warnings.extend(engine_and_background_warnings(info));

    let info_json_path = dest_dir.join("info.json");
    let info_bytes = serde_json::to_vec_pretty(info)?;
    write_atomic(&info_json_path, &info_bytes)?;

    Ok(AcquiredChartPaths {
        level_data_path,
        bgm_path,
        cover_path,
        info_json_path,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_all_known_sonolus_prefixes_and_unknown() {
        let cases = [
            (
                "sekai-best-123",
                None,
                "sekai_best",
                "sonolus.sekai.best",
                ServerStatus::Active,
            ),
            (
                "chcy-abc",
                None,
                "chart_cyanvas",
                "cc.milkbun.org",
                ServerStatus::Active,
            ),
            (
                "chcy-abc",
                Some("0"),
                "chart_cyanvas",
                "cc.milkbun.org",
                ServerStatus::Active,
            ),
            (
                "chcy-abc",
                Some("1"),
                "chart_cyanvas",
                "chart-cyanvas.com",
                ServerStatus::Active,
            ),
            (
                "chcy-abc",
                Some("https://custom.example.org/"),
                "chart_cyanvas",
                "custom.example.org",
                ServerStatus::Active,
            ),
            (
                "ptlv-42",
                None,
                "potato_leaves",
                "ptlv.milkbun.org",
                ServerStatus::Active,
            ),
            (
                "utsk-99",
                None,
                "untitled_sekai",
                "us.pim4n-net.com",
                ServerStatus::Discontinued,
            ),
            (
                "UnCh-xyz",
                None,
                "untitledcharts",
                "untitledcharts.com",
                ServerStatus::Active,
            ),
            (
                "coconut-horizon-7",
                None,
                "horizon",
                "coconut.sonolus.com/horizon",
                ServerStatus::Beta,
            ),
            (
                "sss-1",
                None,
                "sbuga",
                "sonolus.sbuga.com",
                ServerStatus::Active,
            ),
            (
                "local-test",
                None,
                "local_server",
                "localhost:39039",
                ServerStatus::Beta,
            ),
            (
                "coconut-next-sekai-5",
                None,
                "next_sekai",
                "coconut.sonolus.com/next-sekai",
                ServerStatus::Active,
            ),
        ];

        for (id, instance, expected_id, expected_host, expected_status) in cases {
            let src = detect_chart_source(id, instance)
                .unwrap_or_else(|| panic!("expected source for {id:?} (instance={instance:?})"));
            assert_eq!(src.id, expected_id, "id mismatch for {id}");
            assert_eq!(src.host, expected_host, "host mismatch for {id}");
            assert_eq!(src.status, expected_status, "status mismatch for {id}");
            assert!(src.color_hex.starts_with('#'));
        }

        assert!(detect_chart_source("unknown-chart-1", None).is_none());
        assert!(detect_chart_source("", None).is_none());
    }

    #[test]
    fn joins_relative_and_passes_absolute_sonolus_urls() {
        assert_eq!(
            join_sonolus_url("https://sonolus.sekai.best/", "/sonolus/repository/abc"),
            "https://sonolus.sekai.best/sonolus/repository/abc"
        );
        assert_eq!(
            join_sonolus_url(
                "https://coconut.sonolus.com/horizon",
                "sonolus/repository/x"
            ),
            "https://coconut.sonolus.com/horizon/sonolus/repository/x"
        );
        assert_eq!(
            join_sonolus_url("https://example.com", "https://cdn.example.net/file.png"),
            "https://cdn.example.net/file.png"
        );
        assert_eq!(
            join_sonolus_url("https://example.com", "http://localhost:39039/file"),
            "http://localhost:39039/file"
        );
        assert_eq!(
            join_sonolus_url("https://example.com/", ""),
            "https://example.com"
        );
    }

    #[test]
    fn builds_level_info_url_with_expected_scheme() {
        let local = detect_chart_source("local-my-chart", None).unwrap();
        assert_eq!(
            level_info_url(&local, "local-my-chart"),
            "http://localhost:39039/sonolus/levels/local-my-chart"
        );

        let remote = detect_chart_source("sekai-best-42", None).unwrap();
        assert_eq!(
            level_info_url(&remote, "sekai-best-42"),
            "https://sonolus.sekai.best/sonolus/levels/sekai-best-42"
        );

        let horizon = detect_chart_source("coconut-horizon-9", None).unwrap();
        assert_eq!(
            level_info_url(&horizon, "coconut-horizon-9"),
            "https://coconut.sonolus.com/horizon/sonolus/levels/coconut-horizon-9"
        );
    }

    #[test]
    fn deserializes_recorded_info_response_and_maps_metadata_overrides() {
        let fixture = r#"{
            "item": {
                "name": "sekai-best-123",
                "title": "Sample Track",
                "artists": "Composer A",
                "author": "Charter B",
                "version": 1,
                "rating": 31,
                "cover": {
                    "url": "/sonolus/repository/cover-hash",
                    "hash": "cover-hash"
                },
                "data": {
                    "url": "https://cdn.example.org/data.gz",
                    "hash": "data-hash"
                },
                "preview": {
                    "url": "/sonolus/repository/preview-hash",
                    "hash": "preview-hash"
                },
                "useBackground": {
                    "useDefault": false,
                    "item": {
                        "name": "bg-1",
                        "title": "Stage Background",
                        "image": {
                            "url": "/sonolus/repository/bg-img",
                            "hash": "bg-img"
                        }
                    }
                },
                "engine": {
                    "name": "next-sekai",
                    "title": "Next SEKAI",
                    "version": 13
                },
                "tags": [
                    { "title": "Master" }
                ]
            }
        }"#;

        let parsed: InfoResponse<LevelInfo> = serde_json::from_str(fixture).unwrap();
        assert_eq!(parsed.item.name, "sekai-best-123");
        assert_eq!(parsed.item.rating, 31);
        assert_eq!(parsed.item.cover.hash, "cover-hash");
        assert!(!parsed.item.use_background.use_default);
        assert_eq!(
            parsed.item.use_background.item.as_ref().unwrap().name,
            "bg-1"
        );
        assert_eq!(parsed.item.engine.name, "next-sekai");
        assert_eq!(parsed.item.tags.len(), 1);

        let overrides = to_metadata_overrides(&parsed.item);
        assert_eq!(overrides.title.as_deref(), Some("Sample Track"));
        assert_eq!(overrides.artists.as_deref(), Some("Composer A"));
        assert_eq!(overrides.author.as_deref(), Some("Charter B"));
        assert_eq!(overrides.difficulty.as_deref(), Some("Master"));
        assert_eq!(overrides.level.as_deref(), Some("31"));
        assert!(overrides.subtitle.is_none());
        assert!(overrides.cover_path.is_none());

        // Empty / default LevelInfo yields all-None overrides.
        let empty = to_metadata_overrides(&LevelInfo::default());
        assert_eq!(empty, ChartMetadataOverrides::default());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn validate_http_url_and_sha1_verification_enforce_bounds() {
        assert!(validate_http_url("https://example.com/chart").is_ok());
        assert!(validate_http_url("http://localhost:39039/sonolus/levels/local-1").is_ok());
        assert!(validate_http_url("").is_err());
        assert!(validate_http_url("file:///etc/passwd").is_err());
        assert!(validate_http_url("ftp://example.com/data").is_err());

        let payload = b"sono-chart-bytes";
        assert!(verify_sha1_if_present(payload, "", "test").is_ok());
        use sha1::{Digest, Sha1};
        let mut hasher = Sha1::new();
        hasher.update(payload);
        let expected = hex::encode(hasher.finalize());
        assert!(verify_sha1_if_present(payload, &expected.to_uppercase(), "test").is_ok());
        assert!(verify_sha1_if_present(
            payload,
            "0000000000000000000000000000000000000000",
            "test"
        )
        .is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn fetch_and_bundle_reject_non_http_urls_without_network() {
        let control = ExportControl::default();
        assert!(fetch_level_info_from_url("file:///tmp/info.json", 5, &control).is_err());
        let dir = tempfile::tempdir().expect("tempdir");
        let source = detect_chart_source("sekai-best-1", None).expect("source");
        let info = LevelInfo {
            data: Srl {
                url: "file:///tmp/level.data".to_owned(),
                hash: String::new(),
            },
            ..Default::default()
        };
        assert!(download_chart_bundle(&source, &info, dir.path(), 5, &control).is_err());
        assert!(!dir.path().join("level.data").exists());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn cancelled_control_stops_before_any_download() {
        let control = ExportControl::default();
        control.cancel();
        let err = download_bytes_curl("https://example.com/level.data", 1024, 5, &control)
            .expect_err("a cancelled acquisition must not download");
        assert!(err.is::<crate::export_control::Cancelled>());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn clearing_a_bundle_removes_only_the_bundle_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        for name in [
            "level.data",
            "bgm.mp3",
            "cover.png",
            "info.json",
            "notes.txt",
        ] {
            std::fs::write(dir.path().join(name), b"old").expect("write fixture");
        }
        clear_chart_bundle_files(dir.path()).expect("clear bundle");
        for name in ["level.data", "bgm.mp3", "cover.png", "info.json"] {
            assert!(!dir.path().join(name).exists(), "{name} should be removed");
        }
        assert!(dir.path().join("notes.txt").exists());
        // An empty or missing destination is not an error.
        clear_chart_bundle_files(dir.path()).expect("second clear is a no-op");
    }

    #[test]
    fn engine_and_background_are_reported_not_silently_ignored() {
        let plain = LevelInfo::default();
        assert!(engine_and_background_warnings(&plain).is_empty());

        let info = LevelInfo {
            engine: EngineInfo {
                name: "next-sekai".to_owned(),
                version: 13,
                ..Default::default()
            },
            use_background: UseItem {
                use_default: false,
                item: Some(BackgroundInfo {
                    name: "bg-1".to_owned(),
                    ..Default::default()
                }),
            },
            ..Default::default()
        };
        let warnings = engine_and_background_warnings(&info);
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("next-sekai") && warnings[0].contains("13"));
        assert!(warnings[1].contains("bg-1"));

        // The default background needs no note.
        let default_bg = LevelInfo {
            use_background: UseItem {
                use_default: true,
                item: None,
            },
            ..Default::default()
        };
        assert!(engine_and_background_warnings(&default_bg).is_empty());
    }

    #[test]
    fn parse_chart_reference_accepts_base_paths() {
        let (src, name) = parse_chart_reference(
            "https://coconut.sonolus.com/next-sekai/levels/my-chart",
            None,
        )
        .expect("base path URL should parse");
        assert_eq!(src.host, "coconut.sonolus.com/next-sekai");
        assert_eq!(name, "my-chart");
        assert_eq!(
            level_info_url(&src, &name),
            "https://coconut.sonolus.com/next-sekai/sonolus/levels/my-chart"
        );

        let (with_sonolus, _) = parse_chart_reference(
            "https://coconut.sonolus.com/next-sekai/sonolus/levels/my-chart/",
            None,
        )
        .expect("base path with /sonolus/ should parse");
        assert_eq!(with_sonolus.host, "coconut.sonolus.com/next-sekai");

        // The level name must directly follow `levels`.
        assert!(
            parse_chart_reference("https://coconut.sonolus.com/next-sekai/levels/a/b", None)
                .is_none()
        );
        assert!(parse_chart_reference("https://coconut.sonolus.com/next-sekai/x", None).is_none());
    }

    #[test]
    fn parse_chart_reference_handles_full_sonolus_urls() {
        let (src, name) = parse_chart_reference("https://sono.nexint.ca/levels/Signal", None)
            .expect("should parse custom level URL");
        assert_eq!(src.host, "sono.nexint.ca");
        assert_eq!(name, "Signal");
        assert_eq!(
            level_info_url(&src, &name),
            "https://sono.nexint.ca/sonolus/levels/Signal"
        );

        let (src2, name2) =
            parse_chart_reference("https://sono.nexint.ca/sonolus/levels/Signal/", None)
                .expect("should parse /sonolus/levels URL");
        assert_eq!(src2.host, "sono.nexint.ca");
        assert_eq!(name2, "Signal");

        let (src3, name3) =
            parse_chart_reference("sekai-best-123", None).expect("prefixed ID still works");
        assert_eq!(src3.id, "sekai_best");
        assert_eq!(name3, "sekai-best-123");

        assert!(parse_chart_reference("https://sono.nexint.ca/levels/", None).is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "live network test against https://sono.nexint.ca/levels/Signal"]
    fn live_acquire_signal_from_nexint() {
        let (src, name) =
            parse_chart_reference("https://sono.nexint.ca/levels/Signal", None).expect("parse URL");
        let control = ExportControl::default();
        let info = fetch_level_info(&src, &name, 30, &control)
            .expect("fetch LevelInfo from sono.nexint.ca");
        assert_eq!(info.title, "Signal");
        assert_eq!(info.artists, "VirtualCQP");
        assert_eq!(info.rating, 29);
        let dir = tempfile::tempdir().expect("tempdir");
        let paths =
            download_chart_bundle(&src, &info, dir.path(), 60, &control).expect("download bundle");
        assert!(paths.level_data_path.is_file());
        assert!(paths.bgm_path.as_ref().is_some_and(|p| p.is_file()));
        assert!(paths.cover_path.as_ref().is_some_and(|p| p.is_file()));
        println!(
            "LIVE SIGNAL ACQUIRED: title={} artists={} rating={} data={} bgm={:?} cover={:?}",
            info.title,
            info.artists,
            info.rating,
            paths.level_data_path.display(),
            paths.bgm_path,
            paths.cover_path
        );
    }

    #[test]
    fn parse_chart_reference_scheme_is_case_insensitive_and_never_panics() {
        let (src, name) = parse_chart_reference("HTTPS://sono.nexint.ca/levels/Signal", None)
            .expect("URL schemes are case-insensitive");
        assert_eq!(src.host, "sono.nexint.ca");
        assert_eq!(name, "Signal");
        let (local, name) = parse_chart_reference("Http://localhost:3000/levels/Signal", None)
            .expect("mixed-case http scheme");
        assert_eq!(local.id, "local_server");
        assert_eq!(name, "Signal");
        assert!(parse_chart_reference("HTTPS://host/levels/a/b", None).is_none());
        assert!(parse_chart_reference("ftp://host/levels/x", None).is_none());
        assert!(parse_chart_reference("htt", None).is_none());
        assert!(parse_chart_reference("\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}://x", None).is_none());
    }
}
