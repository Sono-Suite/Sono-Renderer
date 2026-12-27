//! Experimental Svelte desktop shell powered by `tao` + `wry`.
//!
//! Gated behind `--features svelte-ui` so headless CLI, WASM, and
//! `web/crates/renderer-core` builds remain completely isolated from WebView
//! dependencies. Uses a strict custom protocol (`sono://localhost/...`) to
//! serve bundled static frontend assets locally with path-traversal protection
//! and restricts privileged IPC commands to the trusted bundled origin.

use crate::app_service::AppService;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

pub const PROTOCOL_VERSION: u32 = 1;
pub const CUSTOM_SCHEME: &str = "sono";
pub const TRUSTED_ORIGIN: &str = "sono://localhost";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcRequest {
    pub protocol_version: u32,
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcResponse {
    pub kind: &'static str,
    pub protocol_version: u32,
    pub id: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<IpcError>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcError {
    pub code: &'static str,
    pub message: String,
    pub recoverable: bool,
}

impl IpcResponse {
    fn success(id: u64, result: Value) -> Self {
        Self {
            kind: "response",
            protocol_version: PROTOCOL_VERSION,
            id,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    fn err(id: u64, code: &'static str, message: impl Into<String>) -> Self {
        let recoverable = matches!(code, "invalid_argument" | "io_error" | "not_found");
        Self::err_with_recoverable(id, code, message, recoverable)
    }

    fn err_with_recoverable(
        id: u64,
        code: &'static str,
        message: impl Into<String>,
        recoverable: bool,
    ) -> Self {
        Self {
            kind: "response",
            protocol_version: PROTOCOL_VERSION,
            id,
            ok: false,
            result: None,
            error: Some(IpcError {
                code,
                message: message.into(),
                recoverable,
            }),
        }
    }
}

/// Returns `true` only for requests originating from the trusted bundled app origin.
pub fn is_trusted_origin(uri: &str) -> bool {
    uri == TRUSTED_ORIGIN
        || uri.starts_with("sono://localhost/")
        || uri.starts_with("http://sono.localhost/")
        || uri == "http://sono.localhost"
}

/// Resolve a request path strictly inside `root`, rejecting traversal attempts.
/// Supports SvelteKit `adapter-static` routes (`/_site/renderer`, `/renderer`,
/// `<path>.html`, `<path>/index.html`, and extension-less SPA fallback to `200.html`).
pub fn resolve_bundled_asset_path(root: &Path, request_path: &str) -> Option<PathBuf> {
    let trimmed = request_path
        .split(['?', '#'])
        .next()
        .unwrap_or("/")
        .trim_start_matches('/')
        .trim_end_matches('/');
    let rel = if trimmed.is_empty() {
        "index.html"
    } else {
        trimmed
    };
    let candidate = Path::new(rel);
    if candidate.is_absolute()
        || candidate.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return None;
    }
    let full = root.join(candidate);
    if full.is_file() {
        return Some(full);
    }
    // SvelteKit adapter-static route resolution for extension-less app routes.
    let lower = rel.to_ascii_lowercase();
    let is_system_probe = lower.starts_with("etc/")
        || lower.starts_with("proc/")
        || lower.starts_with("sys/")
        || lower.starts_with("windows/");
    if candidate.extension().is_none() && !is_system_probe {
        let html = root.join(format!("{rel}.html"));
        if html.is_file() {
            return Some(html);
        }
        let site_html = root.join("_site").join(format!("{rel}.html"));
        if site_html.is_file() {
            return Some(site_html);
        }
        let dir_index = full.join("index.html");
        if dir_index.is_file() {
            return Some(dir_index);
        }
        let spa_fallback = root.join("200.html");
        if spa_fallback.is_file() {
            return Some(spa_fallback);
        }
        let root_index = root.join("index.html");
        if root_index.is_file() {
            return Some(root_index);
        }
    }
    None
}

fn mime_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("ttf") => "font/ttf",
        Some("woff2") => "font/woff2",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn validate_web_build_dir(dir: &Path) -> Result<()> {
    if !dir.join("index.html").is_file() {
        bail!("missing frontend entrypoint: {}/index.html", dir.display());
    }
    if !dir.join("_site").join("renderer.html").is_file() && !dir.join("200.html").is_file() {
        bail!(
            "missing renderer entrypoint: expected `_site/renderer.html` or `200.html` under {}",
            dir.display()
        );
    }
    Ok(())
}

fn locate_web_build_dir() -> Result<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = dir.join("web-build");
            if validate_web_build_dir(&bundled).is_ok() {
                return Ok(bundled);
            }
        }
    }
    let dev_build = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web/build");
    if validate_web_build_dir(&dev_build).is_ok() {
        return Ok(dev_build);
    }
    bail!(
        "bundled Svelte frontend assets not found or incomplete (expected `web-build/_site/renderer.html` beside executable or `web/build/_site/renderer.html`)"
    )
}

pub fn desktop_capabilities_json() -> Value {
    json!({
        "platform": "desktop",
        "protocolVersion": PROTOCOL_VERSION,
        "backends": ["cpu", "wgpu"],
        "executionModes": ["interpreter", "compiled", "sono-gcc"],
        "hudModes": ["faithful", "fast"],
        "directNvenc": cfg!(windows),
        "hwMvDecode": true,
        "hwVideoEncode": true,
        "filesystemAccess": true,
        "experimentalVm": true,
        "additiveParticles": true,
        "chartPresentation": true,
        "watermark": true,
        "replayTouch": true,
        "interfaceSwitch": true,
    })
}

/// Shared mutable desktop shell state guarded by a mutex for IPC dispatch.
pub struct DesktopUiState {
    pub service: AppService,
    pub config: crate::render::RenderConfig,
    pub active_exports: std::collections::HashMap<String, crate::export_control::ExportControl>,
    pub next_job_id: u64,
}

impl DesktopUiState {
    pub fn new(service: AppService) -> Self {
        Self {
            service,
            config: crate::render::RenderConfig::default(),
            active_exports: std::collections::HashMap::new(),
            next_job_id: 1,
        }
    }
}

/// Dispatch one validated IPC request against the shared `DesktopUiState`.
pub fn dispatch_ipc(state: &Arc<Mutex<DesktopUiState>>, raw: &str) -> IpcResponse {
    let req: IpcRequest = match serde_json::from_str(raw) {
        Ok(r) => r,
        Err(err) => {
            return IpcResponse::err(0, "invalid_argument", format!("invalid IPC JSON: {err}"))
        }
    };
    if req.protocol_version != PROTOCOL_VERSION {
        return IpcResponse::err(
            req.id,
            "invalid_argument",
            format!("unsupported protocolVersion {}", req.protocol_version),
        );
    }
    let mut guard = match state.lock() {
        Ok(g) => g,
        Err(_) => {
            return IpcResponse::err(req.id, "internal_error", "DesktopUiState lock poisoned")
        }
    };
    match req.method.as_str() {
        "getCapabilities" => IpcResponse::success(req.id, desktop_capabilities_json()),
        "getDiagnostics" => IpcResponse::success(
            req.id,
            json!({
                "platform": "desktop",
                "protocolVersion": PROTOCOL_VERSION,
                "activeJobs": guard.active_exports.len(),
                "rendererVersion": env!("CARGO_PKG_VERSION"),
            }),
        ),
        "getPreferences" => match serde_json::to_value(&guard.service.preferences) {
            Ok(v) => IpcResponse::success(req.id, v),
            Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
        },
        "getSettings" => match serde_json::to_value(&guard.config) {
            Ok(v) => IpcResponse::success(req.id, v),
            Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
        },
        "resetSettings" => {
            guard.config = crate::render::RenderConfig::default();
            guard.service.reset_render_config();
            match serde_json::to_value(&guard.config) {
                Ok(v) => IpcResponse::success(req.id, v),
                Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
            }
        }
        "getPreviewState" => match serde_json::to_value(&guard.service.preview_state) {
            Ok(v) => IpcResponse::success(req.id, v),
            Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
        },
        "previewInit" => {
            let width = req
                .params
                .get("width")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let height = req
                .params
                .get("height")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let stage = req.params.get("stage").and_then(|v| v.as_str());
            let initial_time = req
                .params
                .get("initialTimeSeconds")
                .and_then(|v| v.as_f64());
            match guard
                .service
                .preview_init(width, height, stage, initial_time)
            {
                Ok(state) => match serde_json::to_value(state) {
                    Ok(v) => IpcResponse::success(req.id, v),
                    Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
                },
                Err(err) => IpcResponse::err(req.id, "invalid_argument", format!("{err:#}")),
            }
        }
        "previewPlay" => match serde_json::to_value(guard.service.preview_set_playing(true)) {
            Ok(v) => IpcResponse::success(req.id, v),
            Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
        },
        "previewPause" => match serde_json::to_value(guard.service.preview_set_playing(false)) {
            Ok(v) => IpcResponse::success(req.id, v),
            Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
        },
        "previewSeek" => {
            let Some(t) = req.params.get("timeSeconds").and_then(|v| v.as_f64()) else {
                return IpcResponse::err(
                    req.id,
                    "invalid_argument",
                    "timeSeconds must be a finite number",
                );
            };
            match guard.service.preview_seek(t) {
                Ok(state) => match serde_json::to_value(state) {
                    Ok(v) => IpcResponse::success(req.id, v),
                    Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
                },
                Err(err) => IpcResponse::err(req.id, "invalid_argument", format!("{err:#}")),
            }
        }
        "previewResize" => {
            let width = req
                .params
                .get("width")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            let height = req
                .params
                .get("height")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as u32;
            match guard.service.preview_resize(width, height) {
                Ok(state) => match serde_json::to_value(state) {
                    Ok(v) => IpcResponse::success(req.id, v),
                    Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
                },
                Err(err) => IpcResponse::err(req.id, "invalid_argument", format!("{err:#}")),
            }
        }
        "setPreviewStage" => {
            let Some(stage) = req.params.get("stage").and_then(|v| v.as_str()) else {
                return IpcResponse::err(
                    req.id,
                    "invalid_argument",
                    "stage must be 'intro', 'gameplay', or 'results'",
                );
            };
            match guard.service.preview_set_stage(stage) {
                Ok(state) => match serde_json::to_value(state) {
                    Ok(v) => IpcResponse::success(req.id, v),
                    Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
                },
                Err(err) => IpcResponse::err(req.id, "invalid_argument", format!("{err:#}")),
            }
        }
        "previewDispose" => match serde_json::to_value(guard.service.preview_dispose()) {
            Ok(v) => IpcResponse::success(req.id, v),
            Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
        },
        "acquireChart" => {
            let chart_id = req
                .params
                .get("chartId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if chart_id.is_empty() {
                return IpcResponse::err(
                    req.id,
                    "invalid_argument",
                    "chartId must be a non-empty string",
                );
            }
            let instance = req.params.get("instance").and_then(|v| v.as_str());
            let fetch = req
                .params
                .get("fetch")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let sanitized_id: String = chart_id
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let dest_dir = req
                .params
                .get("destDir")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    crate::store_paths::user_data_root()
                        .join("acquired-charts")
                        .join(sanitized_id)
                });
            match guard
                .service
                .acquire_chart(chart_id, instance, &dest_dir, fetch)
            {
                Ok(outcome) => match serde_json::to_value(outcome) {
                    Ok(v) => IpcResponse::success(req.id, v),
                    Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
                },
                Err(err) => IpcResponse::err(
                    req.id,
                    if fetch {
                        "io_error"
                    } else {
                        "invalid_argument"
                    },
                    format!("{err:#}"),
                ),
            }
        }
        "setSettings" => {
            let candidate: crate::render::RenderConfig =
                match serde_json::from_value(req.params.clone()) {
                    Ok(c) => c,
                    Err(err) => {
                        return IpcResponse::err(
                            req.id,
                            "invalid_argument",
                            format!("invalid RenderConfig: {err}"),
                        )
                    }
                };
            if let Err(err) = guard.service.validate_export(&candidate) {
                return IpcResponse::err(req.id, "invalid_argument", format!("{err:#}"));
            }
            guard.config = candidate;
            IpcResponse::success(req.id, json!({ "updated": true }))
        }
        "setWatermark" => {
            let candidate: crate::watermark::WatermarkConfig =
                match serde_json::from_value(req.params.clone()) {
                    Ok(c) => c,
                    Err(err) => {
                        return IpcResponse::err(
                            req.id,
                            "invalid_argument",
                            format!("invalid WatermarkConfig: {err}"),
                        )
                    }
                };
            if let Err(err) = candidate.validate() {
                return IpcResponse::err(req.id, "invalid_argument", format!("{err:#}"));
            }
            guard.config.watermark = candidate;
            IpcResponse::success(req.id, json!({ "updated": true }))
        }
        "setPresentation" => {
            let candidate: crate::chart_presentation::ChartPresentationConfig =
                match serde_json::from_value(req.params.clone()) {
                    Ok(c) => c,
                    Err(err) => {
                        return IpcResponse::err(
                            req.id,
                            "invalid_argument",
                            format!("invalid ChartPresentationConfig: {err}"),
                        )
                    }
                };
            if let Err(err) = candidate.validate() {
                return IpcResponse::err(req.id, "invalid_argument", format!("{err:#}"));
            }
            guard.config.presentation = candidate;
            IpcResponse::success(req.id, json!({ "updated": true }))
        }
        "loadChartResources" => {
            let mut candidate = guard.config.clone();
            if let Some(level_str) = req.params.get("levelPath").and_then(|v| v.as_str()) {
                let trimmed = level_str.trim();
                if trimmed.is_empty() {
                    return IpcResponse::err(
                        req.id,
                        "invalid_argument",
                        "levelPath must not be empty",
                    );
                }
                candidate.level = PathBuf::from(trimmed);
            }
            if candidate.level.as_os_str().is_empty() {
                return IpcResponse::err(
                    req.id,
                    "invalid_argument",
                    "no levelPath provided and active config has no level",
                );
            }
            let resolved = match guard.service.resolve_chart(&candidate) {
                Ok(r) => r,
                Err(err) => {
                    return IpcResponse::err(req.id, "invalid_argument", format!("{err:#}"))
                }
            };
            guard.config.level = resolved.level_path.clone();
            match serde_json::to_value(&resolved) {
                Ok(v) => IpcResponse::success(req.id, v),
                Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
            }
        }
        "captureFrame" => IpcResponse::err_with_recoverable(
            req.id,
            "unsupported_capability",
            "Native child wgpu::Surface captureFrame is not yet attached in desktop IPC",
            true,
        ),
        "listProfiles" => match crate::config_profiles::ConfigProfileManager::open_default()
            .and_then(|mgr| mgr.list())
        {
            Ok(profiles) => {
                let items: Vec<Value> = profiles
                    .into_iter()
                    .map(|p| {
                        let config = serde_json::to_value(&p.config).unwrap_or_else(|_| json!({}));
                        json!({ "id": p.id, "name": p.name, "config": config })
                    })
                    .collect();
                IpcResponse::success(req.id, Value::Array(items))
            }
            Err(err) => IpcResponse::err(req.id, "io_error", format!("{err:#}")),
        },
        "saveProfile" => {
            let name = req
                .params
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if name.is_empty() {
                return IpcResponse::err(
                    req.id,
                    "invalid_argument",
                    "profile name must not be empty",
                );
            }
            let config = if let Some(raw_config) = req.params.get("config") {
                match serde_json::from_value::<crate::render::RenderConfig>(raw_config.clone()) {
                    Ok(c) => c,
                    Err(err) => {
                        return IpcResponse::err(
                            req.id,
                            "invalid_argument",
                            format!("invalid profile config: {err}"),
                        )
                    }
                }
            } else {
                guard.config.clone()
            };
            match crate::config_profiles::ConfigProfileManager::open_default()
                .and_then(|mgr| mgr.create(name, config))
            {
                Ok(profile) => {
                    let config =
                        serde_json::to_value(&profile.config).unwrap_or_else(|_| json!({}));
                    IpcResponse::success(
                        req.id,
                        json!({ "id": profile.id, "name": profile.name, "config": config }),
                    )
                }
                Err(err) => IpcResponse::err(req.id, "io_error", format!("{err:#}")),
            }
        }
        "deleteProfile" => {
            let id = req
                .params
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if id.is_empty() {
                return IpcResponse::err(
                    req.id,
                    "invalid_argument",
                    "profile id must not be empty",
                );
            }
            match crate::config_profiles::ConfigProfileManager::open_default()
                .and_then(|mgr| mgr.delete(id))
            {
                Ok(_) => IpcResponse::success(req.id, json!({ "deleted": true })),
                Err(err) => IpcResponse::err(req.id, "io_error", format!("{err:#}")),
            }
        }
        "submitExport" => {
            let config = if let Some(raw_config) = req.params.get("config") {
                match serde_json::from_value::<crate::render::RenderConfig>(raw_config.clone()) {
                    Ok(c) => c,
                    Err(err) => {
                        return IpcResponse::err(
                            req.id,
                            "invalid_argument",
                            format!("invalid export config: {err}"),
                        )
                    }
                }
            } else {
                guard.config.clone()
            };
            if let Err(err) = guard.service.validate_export(&config) {
                return IpcResponse::err(req.id, "invalid_argument", format!("{err:#}"));
            }
            let job_id = format!("export-{}", guard.next_job_id);
            guard.next_job_id = guard.next_job_id.saturating_add(1);
            let control = crate::export_control::ExportControl::default();
            guard.active_exports.insert(job_id.clone(), control.clone());
            let cleanup_state = Arc::clone(state);
            let cleanup_job_id = job_id.clone();
            std::thread::spawn(move || {
                let result = crate::video_export::export_config_controlled(
                    &config,
                    Box::new(|_| {}),
                    control,
                );
                if let Err(err) = result {
                    log::warn!("Background export {cleanup_job_id} failed: {err:#}");
                }
                if let Ok(mut g) = cleanup_state.lock() {
                    g.active_exports.remove(&cleanup_job_id);
                }
            });
            IpcResponse::success(req.id, json!({ "jobId": job_id, "status": "started" }))
        }
        "cancelExport" => {
            let job_id = req
                .params
                .get("jobId")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if job_id.is_empty() {
                return IpcResponse::err(req.id, "invalid_argument", "jobId must not be empty");
            }
            if let Some(control) = guard.active_exports.get(job_id) {
                control.cancel();
                IpcResponse::success(req.id, json!({ "jobId": job_id, "cancelled": true }))
            } else {
                IpcResponse::err(
                    req.id,
                    "not_found",
                    format!("export job '{job_id}' was not found"),
                )
            }
        }
        "requestInterfaceSwitch" => {
            let target = req
                .params
                .get("target")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let enable_svelte = match target {
                "svelte" => true,
                "native" => false,
                _ => {
                    return IpcResponse::err(
                        req.id,
                        "invalid_argument",
                        "target must be 'native' or 'svelte'",
                    )
                }
            };
            guard.service.preferences.experimental_svelte_ui = enable_svelte;
            if let Err(err) = guard.service.save_preferences() {
                return IpcResponse::err(req.id, "io_error", format!("{err:#}"));
            }
            IpcResponse::success(req.id, json!({ "target": target, "restartRequired": true }))
        }
        "restartApplication" => match std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .args(std::env::args_os().skip(1))
                .spawn()
        }) {
            Ok(_) => {
                std::process::exit(0);
            }
            Err(err) => IpcResponse::err(req.id, "io_error", format!("restart failed: {err}")),
        },
        other => IpcResponse::err(
            req.id,
            "unsupported_capability",
            format!("unknown IPC method '{other}'"),
        ),
    }
}

/// Persist fallback to the stable `egui` interface after an experimental
/// Svelte WebView initialization failure so the next launch never crash-loops.
pub fn fallback_to_native_on_failure(service: &mut AppService, err: &anyhow::Error) -> String {
    service.preferences.experimental_svelte_ui = false;
    match service.save_preferences() {
        Ok(()) => format!(
            "Experimental Svelte UI failed to initialize ({err:#}); reverted to native egui interface."
        ),
        Err(save_err) => format!(
            "Experimental Svelte UI failed to initialize ({err:#}); falling back to native egui interface (could not persist reset: {save_err:#})."
        ),
    }
}

/// Launch the experimental Svelte desktop shell using `tao` + `wry`.
///
/// Any initialization failure returns an `Err` so `launch_preferred_ui()` can
/// fall back automatically to the stable `egui` interface.
pub fn launch() -> Result<()> {
    let web_root = locate_web_build_dir()?;
    let service = Arc::new(Mutex::new(DesktopUiState::new(
        AppService::open_default().context("initializing shared AppService for Svelte UI")?,
    )));
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let ipc_proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Sono-Renderer (Experimental Svelte UI)")
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(960.0, 640.0))
        .build(&event_loop)
        .context("creating Tao window for experimental Svelte UI")?;

    let protocol_root = web_root.clone();
    let ipc_service = Arc::clone(&service);
    let webview = WebViewBuilder::new()
        .with_custom_protocol(CUSTOM_SCHEME.into(), move |_id, request| {
            let path = request.uri().path();
            if let Some(file) = resolve_bundled_asset_path(&protocol_root, path) {
                if let Ok(bytes) = std::fs::read(&file) {
                    return http::Response::builder()
                        .status(200)
                        .header("Content-Type", mime_type_for(&file))
                        .body(std::borrow::Cow::Owned(bytes))
                        .unwrap_or_else(|_| {
                            http::Response::new(std::borrow::Cow::Borrowed(&[][..]))
                        });
                }
            }
            http::Response::builder()
                .status(404)
                .header("Content-Type", "text/plain; charset=utf-8")
                .body(std::borrow::Cow::Borrowed(b"Not Found" as &[u8]))
                .unwrap_or_else(|_| http::Response::new(std::borrow::Cow::Borrowed(&[][..])))
        })
        .with_navigation_handler(|uri| is_trusted_origin(&uri))
        .with_ipc_handler(move |request| {
            let uri = request.uri().to_string();
            if !is_trusted_origin(&uri) {
                log::warn!("Rejected IPC from untrusted origin: {uri}");
                return;
            }
            let response = dispatch_ipc(&ipc_service, request.body());
            if let Ok(json) = serde_json::to_string(&response) {
                if ipc_proxy.send_event(json).is_err() {
                    log::warn!("Failed to queue IPC response for WebView event loop");
                }
            }
        })
        .with_url(&format!("{TRUSTED_ORIGIN}/_site/renderer"))
        .build(&window)
        .context("initializing Wry WebView for experimental Svelte UI")?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(json) => {
                let script = format!("window.__sonoIpcReceive?.({json});");
                if let Err(err) = webview.evaluate_script(&script) {
                    log::warn!("Failed to deliver IPC response to WebView: {err}");
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_service() -> (tempfile::TempDir, Arc<Mutex<DesktopUiState>>) {
        let dir = tempfile::tempdir().expect("tempdir");
        let prefs_path = dir.path().join("workspace-preferences.json");
        let service = AppService::open(prefs_path).expect("open AppService");
        (dir, Arc::new(Mutex::new(DesktopUiState::new(service))))
    }

    #[test]
    fn is_trusted_origin_allows_only_bundled_app_origins() {
        assert!(is_trusted_origin("sono://localhost"));
        assert!(is_trusted_origin("sono://localhost/"));
        assert!(is_trusted_origin("sono://localhost/settings/presentation"));
        assert!(is_trusted_origin("http://sono.localhost"));
        assert!(is_trusted_origin("http://sono.localhost/index.html"));

        assert!(!is_trusted_origin("https://evil.example"));
        assert!(!is_trusted_origin("https://evil.example/sono://localhost"));
        assert!(!is_trusted_origin("file:///etc/passwd"));
        assert!(!is_trusted_origin("javascript:alert(1)"));
        assert!(!is_trusted_origin("http://sono.localhost.evil.example/"));
    }

    #[test]
    fn resolve_bundled_asset_path_handles_root_and_blocks_traversal() {
        let dir = tempfile::tempdir().expect("tempdir");
        let index = dir.path().join("index.html");
        let spa = dir.path().join("200.html");
        let site_dir = dir.path().join("_site");
        std::fs::create_dir_all(&site_dir).unwrap();
        let renderer_html = site_dir.join("renderer.html");
        std::fs::write(&index, b"<!doctype html>").unwrap();
        std::fs::write(&spa, b"<!doctype html>").unwrap();
        std::fs::write(&renderer_html, b"<!doctype html>").unwrap();

        assert_eq!(
            resolve_bundled_asset_path(dir.path(), "/"),
            Some(index.clone())
        );
        assert_eq!(resolve_bundled_asset_path(dir.path(), "/?v=1"), Some(index));
        assert_eq!(
            resolve_bundled_asset_path(dir.path(), "/_site/renderer"),
            Some(renderer_html.clone())
        );
        assert_eq!(
            resolve_bundled_asset_path(dir.path(), "/renderer"),
            Some(renderer_html)
        );
        assert_eq!(
            resolve_bundled_asset_path(dir.path(), "/settings/presentation"),
            Some(spa)
        );
        assert_eq!(
            resolve_bundled_asset_path(dir.path(), "/missing.wasm"),
            None
        );
        assert_eq!(resolve_bundled_asset_path(dir.path(), "/../secret"), None);
        assert_eq!(
            resolve_bundled_asset_path(dir.path(), "../index.html"),
            None
        );
        assert_eq!(resolve_bundled_asset_path(dir.path(), "/etc/passwd"), None);
        assert_eq!(
            resolve_bundled_asset_path(dir.path(), "C:\\Windows\\System32\\cmd.exe"),
            None
        );
    }

    #[test]
    fn validate_web_build_dir_rejects_missing_renderer_entrypoint() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(validate_web_build_dir(dir.path()).is_err());
        std::fs::write(dir.path().join("index.html"), b"<!doctype html>").unwrap();
        assert!(validate_web_build_dir(dir.path()).is_err());
        std::fs::create_dir_all(dir.path().join("_site")).unwrap();
        std::fs::write(
            dir.path().join("_site").join("renderer.html"),
            b"<!doctype html>",
        )
        .unwrap();
        assert!(validate_web_build_dir(dir.path()).is_ok());
    }

    #[test]
    fn dispatch_ipc_handles_core_methods_and_error_cases() {
        let (_dir, service) = test_service();

        let caps = dispatch_ipc(
            &service,
            r#"{"protocolVersion":1,"id":1,"method":"getCapabilities"}"#,
        );
        assert_eq!(caps.kind, "response");
        assert!(caps.ok);
        assert_eq!(caps.id, 1);
        assert_eq!(
            caps.result.as_ref().and_then(|v| v["platform"].as_str()),
            Some("desktop")
        );

        let diag = dispatch_ipc(
            &service,
            r#"{"protocolVersion":1,"id":6,"method":"getDiagnostics"}"#,
        );
        assert_eq!(diag.kind, "response");
        assert!(diag.ok);
        assert_eq!(diag.id, 6);
        assert_eq!(
            diag.result.as_ref().and_then(|v| v["platform"].as_str()),
            Some("desktop")
        );
        assert_eq!(
            diag.result
                .as_ref()
                .and_then(|v| v["protocolVersion"].as_u64()),
            Some(u64::from(PROTOCOL_VERSION))
        );
        assert_eq!(
            diag.result.as_ref().and_then(|v| v["activeJobs"].as_u64()),
            Some(0)
        );
        assert_eq!(
            diag.result
                .as_ref()
                .and_then(|v| v["rendererVersion"].as_str()),
            Some(env!("CARGO_PKG_VERSION"))
        );

        let prefs = dispatch_ipc(
            &service,
            r#"{"protocolVersion":1,"id":2,"method":"getPreferences"}"#,
        );
        assert_eq!(prefs.kind, "response");
        assert!(prefs.ok);
        assert_eq!(prefs.id, 2);
        assert!(prefs.result.is_some());

        let bad_json = dispatch_ipc(&service, "{not valid json");
        assert_eq!(bad_json.kind, "response");
        assert!(!bad_json.ok);
        assert_eq!(
            bad_json.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        assert_eq!(bad_json.error.as_ref().map(|e| e.recoverable), Some(true));

        let bad_ver = dispatch_ipc(
            &service,
            r#"{"protocolVersion":99,"id":3,"method":"getCapabilities"}"#,
        );
        assert_eq!(bad_ver.kind, "response");
        assert!(!bad_ver.ok);
        assert_eq!(bad_ver.id, 3);
        assert_eq!(
            bad_ver.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        assert_eq!(bad_ver.error.as_ref().map(|e| e.recoverable), Some(true));

        let unknown = dispatch_ipc(
            &service,
            r#"{"protocolVersion":1,"id":4,"method":"doesNotExist"}"#,
        );
        assert_eq!(unknown.kind, "response");
        assert!(!unknown.ok);
        assert_eq!(unknown.id, 4);
        assert_eq!(
            unknown.error.as_ref().map(|e| e.code),
            Some("unsupported_capability")
        );
        assert_eq!(unknown.error.as_ref().map(|e| e.recoverable), Some(false));

        let bad_switch = dispatch_ipc(
            &service,
            r#"{"protocolVersion":1,"id":5,"method":"requestInterfaceSwitch","params":{"target":"invalid"}}"#,
        );
        assert_eq!(bad_switch.kind, "response");
        assert!(!bad_switch.ok);
        assert_eq!(bad_switch.id, 5);
        assert_eq!(
            bad_switch.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        assert_eq!(bad_switch.error.as_ref().map(|e| e.recoverable), Some(true));
    }

    #[test]
    fn dispatch_ipc_handles_watermark_presentation_and_profiles() {
        let (_dir, state) = test_service();

        let wm_ok = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":10,"method":"setWatermark","params":{"enabled":false}}"#,
        );
        assert_eq!(wm_ok.kind, "response");
        assert!(wm_ok.ok);
        assert!(!state.lock().unwrap().config.watermark.enabled);

        let pres_ok = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":11,"method":"setPresentation","params":{"enabled":true,"aspect_mode":"4:3","style":{"font_size":42.0}}}"#,
        );
        assert_eq!(pres_ok.kind, "response");
        assert!(pres_ok.ok);
        {
            let guard = state.lock().unwrap();
            assert!(guard.config.presentation.enabled);
            assert_eq!(
                guard.config.presentation.aspect_mode,
                crate::chart_presentation::AspectMode::FourThree
            );
        }

        let pres_bad = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":12,"method":"setPresentation","params":{"enabled":true,"style":{"font_size":999.0}}}"#,
        );
        assert_eq!(pres_bad.kind, "response");
        assert!(!pres_bad.ok);
        assert_eq!(
            pres_bad.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        assert_eq!(pres_bad.error.as_ref().map(|e| e.recoverable), Some(true));

        let profiles = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":13,"method":"listProfiles"}"#,
        );
        assert_eq!(profiles.kind, "response");
        assert!(profiles.ok);
        assert!(profiles
            .result
            .as_ref()
            .and_then(|v| v.as_array())
            .is_some());
    }

    #[test]
    fn dispatch_ipc_validates_profile_mutations_and_cancel_export() {
        let (_dir, state) = test_service();

        let save_empty = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":20,"method":"saveProfile","params":{"name":"   "}}"#,
        );
        assert_eq!(save_empty.kind, "response");
        assert!(!save_empty.ok);
        assert_eq!(
            save_empty.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        assert_eq!(save_empty.error.as_ref().map(|e| e.recoverable), Some(true));

        let delete_empty = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":21,"method":"deleteProfile","params":{"id":""}}"#,
        );
        assert_eq!(delete_empty.kind, "response");
        assert!(!delete_empty.ok);
        assert_eq!(
            delete_empty.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        assert_eq!(
            delete_empty.error.as_ref().map(|e| e.recoverable),
            Some(true)
        );

        let cancel_missing = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":22,"method":"cancelExport","params":{"jobId":"export-999"}}"#,
        );
        assert_eq!(cancel_missing.kind, "response");
        assert!(!cancel_missing.ok);
        assert_eq!(
            cancel_missing.error.as_ref().map(|e| e.code),
            Some("not_found")
        );
        assert_eq!(
            cancel_missing.error.as_ref().map(|e| e.recoverable),
            Some(true)
        );
    }

    #[test]
    fn dispatch_ipc_handles_preview_settings_and_acquire_chart() {
        let (_dir, state) = test_service();

        let settings = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":30,"method":"getSettings"}"#,
        );
        assert_eq!(settings.kind, "response");
        assert!(settings.ok);

        let reset = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":31,"method":"resetSettings"}"#,
        );
        assert!(reset.ok);

        let init = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":32,"method":"previewInit","params":{"width":1280,"height":720,"stage":"intro","initialTimeSeconds":0.5}}"#,
        );
        assert!(init.ok);
        assert_eq!(
            init.result
                .as_ref()
                .and_then(|v| v["initialized"].as_bool()),
            Some(true)
        );

        let play = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":33,"method":"previewPlay"}"#,
        );
        assert_eq!(
            play.result.as_ref().and_then(|v| v["playing"].as_bool()),
            Some(true)
        );

        let seek = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":34,"method":"previewSeek","params":{"timeSeconds":2.5}}"#,
        );
        assert_eq!(
            seek.result
                .as_ref()
                .and_then(|v| v["currentTimeSeconds"].as_f64()),
            Some(2.5)
        );

        let bad_seek = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":35,"method":"previewSeek","params":{"timeSeconds":-1}}"#,
        );
        assert!(!bad_seek.ok);
        assert_eq!(bad_seek.error.as_ref().map(|e| e.recoverable), Some(true));

        let resize = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":36,"method":"previewResize","params":{"width":1920,"height":1080}}"#,
        );
        assert_eq!(
            resize.result.as_ref().and_then(|v| v["width"].as_u64()),
            Some(1920)
        );

        let stage = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":37,"method":"setPreviewStage","params":{"stage":"results"}}"#,
        );
        assert_eq!(
            stage.result.as_ref().and_then(|v| v["stage"].as_str()),
            Some("results")
        );

        let preview_state = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":38,"method":"getPreviewState"}"#,
        );
        assert!(preview_state.ok);

        let dispose = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":39,"method":"previewDispose"}"#,
        );
        assert_eq!(
            dispose
                .result
                .as_ref()
                .and_then(|v| v["initialized"].as_bool()),
            Some(false)
        );

        let acquire_ok = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":40,"method":"acquireChart","params":{"chartId":"sekai-best-123"}}"#,
        );
        assert!(acquire_ok.ok);
        assert_eq!(
            acquire_ok
                .result
                .as_ref()
                .and_then(|v| v["source"]["id"].as_str()),
            Some("sekai_best")
        );

        let acquire_bad = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":41,"method":"acquireChart","params":{"chartId":"unknown-123"}}"#,
        );
        assert!(!acquire_bad.ok);
        assert_eq!(
            acquire_bad.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
    }

    #[test]
    fn request_interface_switch_and_fallback_avoid_crash_loop() {
        let (dir, state) = test_service();
        let prefs_path = dir.path().join("workspace-preferences.json");

        // Switch to experimental Svelte UI via IPC and verify persistence.
        let to_svelte = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":50,"method":"requestInterfaceSwitch","params":{"target":"svelte"}}"#,
        );
        assert_eq!(to_svelte.kind, "response");
        assert!(to_svelte.ok);
        assert_eq!(
            to_svelte
                .result
                .as_ref()
                .and_then(|v| v["restartRequired"].as_bool()),
            Some(true)
        );
        let reloaded = crate::workspace::WorkspacePreferences::load(&prefs_path).expect("reload");
        assert!(reloaded.experimental_svelte_ui);

        // Simulate WebView init failure -> fallback resets and persists native mode.
        let warning = {
            let mut guard = state.lock().expect("lock");
            fallback_to_native_on_failure(
                &mut guard.service,
                &anyhow::anyhow!("WebView2 runtime unavailable"),
            )
        };
        assert!(warning.contains("reverted to native egui interface"));
        let after_fallback =
            crate::workspace::WorkspacePreferences::load(&prefs_path).expect("reload");
        assert!(
            !after_fallback.experimental_svelte_ui,
            "fallback must clear experimental_svelte_ui to prevent crash loops"
        );

        // Explicit IPC switch back to native stays clean and idempotent.
        let to_native = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":51,"method":"requestInterfaceSwitch","params":{"target":"native"}}"#,
        );
        assert!(to_native.ok);
        assert_eq!(
            to_native.result.as_ref().and_then(|v| v["target"].as_str()),
            Some("native")
        );
        assert!(
            !state
                .lock()
                .expect("lock")
                .service
                .preferences
                .experimental_svelte_ui
        );
    }

    #[test]
    fn dispatch_ipc_capture_frame_and_config_override_validation() {
        let (_dir, state) = test_service();

        let capture = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":60,"method":"captureFrame"}"#,
        );
        assert_eq!(capture.kind, "response");
        assert!(!capture.ok);
        assert_eq!(
            capture.error.as_ref().map(|e| e.code),
            Some("unsupported_capability")
        );
        assert_eq!(capture.error.as_ref().map(|e| e.recoverable), Some(true));

        let bad_profile_cfg = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":61,"method":"saveProfile","params":{"name":"Test","config":"not-an-object"}}"#,
        );
        assert!(!bad_profile_cfg.ok);
        assert_eq!(
            bad_profile_cfg.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );

        let bad_export_cfg = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":62,"method":"submitExport","params":{"config":{"width":0}}}"#,
        );
        assert!(!bad_export_cfg.ok);
        assert_eq!(
            bad_export_cfg.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
    }
}
