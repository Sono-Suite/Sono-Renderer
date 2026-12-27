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
/// Initial route, relative to the bundle root. It is deliberately NOT prefixed
/// with `/_site`: the hooks reroute (`web/src/lib/routing/site.ts`) adds that
/// prefix itself, so starting at `/_site/renderer` would be rerouted to
/// `/_site/_site/renderer` and 404. `resolve_bundled_asset_path` serves
/// `/renderer` from `_site/renderer.html`.
pub const RENDERER_ROUTE_PATH: &str = "/renderer";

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
    /// Opaque tokens issued by `pickPath`. The WebView only ever sees these
    /// tokens (plus a display label); the native side resolves them to paths.
    pub path_tokens: std::collections::HashMap<String, PathBuf>,
    pub next_token_id: u64,
}

impl DesktopUiState {
    pub fn new(service: AppService) -> Self {
        Self {
            service,
            config: crate::render::RenderConfig::default(),
            active_exports: std::collections::HashMap::new(),
            next_job_id: 1,
            path_tokens: std::collections::HashMap::new(),
            next_token_id: 1,
        }
    }

    fn issue_token(&mut self, path: PathBuf) -> String {
        let token = format!("path-{}", self.next_token_id);
        self.next_token_id = self.next_token_id.saturating_add(1);
        self.path_tokens.insert(token.clone(), path);
        token
    }

    fn resolve_token(&self, value: &Value) -> Result<Option<PathBuf>, String> {
        match value {
            Value::Null => Ok(None),
            Value::Object(map) if map.get("kind").and_then(Value::as_str) == Some("path_token") => {
                let token = map
                    .get("token")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                self.path_tokens
                    .get(token)
                    .cloned()
                    .map(Some)
                    .ok_or_else(|| format!("unknown or expired path token '{token}'"))
            }
            _ => Err("expected a path_token handle issued by pickPath".to_string()),
        }
    }
}

/// Sink that queues a serialized IPC envelope for delivery on the WebView
/// event loop. Used for responses and for pushed export events.
pub type EventSink = Arc<dyn Fn(String) + Send + Sync>;

/// Build a pushed `kind: "event"` envelope matching `parseDesktopIpcMessage`.
pub fn event_envelope(event: Value) -> String {
    let mut event = event;
    if let Some(obj) = event.as_object_mut() {
        obj.insert("protocolVersion".into(), json!(PROTOCOL_VERSION));
    }
    json!({ "protocolVersion": PROTOCOL_VERSION, "kind": "event", "event": event }).to_string()
}

/// Upper bound on captured pixels so the base64 IPC payload stays bounded
/// (1920x1080 RGB24 is about 6.2 MB raw, about 8.3 MB base64).
pub const MAX_CAPTURE_PIXELS: u64 = 1920 * 1080;

/// Standard RFC 4648 base64 with padding. Local to avoid a new dependency.
pub fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Render the current preview time through the native `RenderConfig::render_frame`
/// pipeline (the same Watch/skin/background/particle/UI path as export) and return
/// raw RGB24 bytes as base64, matching `CapturedFrame` (`format: 'rgb24'`) in
/// `web/src/lib/renderer/api-contract.ts`.
fn capture_frame(state: &mut DesktopUiState, id: u64, params: &Value) -> IpcResponse {
    if !state.service.preview_state.initialized {
        return IpcResponse::err(id, "not_loaded", "captureFrame requires previewInit first");
    }
    if state.config.level.as_os_str().is_empty() {
        return IpcResponse::err(id, "not_loaded", "no chart is loaded for captureFrame");
    }
    let stage = state.service.preview_state.stage.clone();
    if stage != "gameplay" {
        return IpcResponse::err_with_recoverable(
            id,
            "unsupported_capability",
            format!("captureFrame renders the gameplay stage only (current stage '{stage}')"),
            true,
        );
    }
    let time = match params.get("timeSeconds") {
        None | Some(Value::Null) => state.service.preview_state.current_time_seconds,
        Some(value) => match value.as_f64() {
            Some(t) if t.is_finite() && t >= 0.0 => t,
            _ => {
                return IpcResponse::err(
                    id,
                    "invalid_argument",
                    "timeSeconds must be a finite number >= 0",
                )
            }
        },
    };
    let (width, height) = (state.config.width, state.config.height);
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels > MAX_CAPTURE_PIXELS {
        return IpcResponse::err(
            id,
            "invalid_argument",
            format!("capture size {width}x{height} must be within 1..=1920x1080 pixels"),
        );
    }
    let frame = match state.config.render_frame(time) {
        Ok(frame) => frame,
        Err(err) => return IpcResponse::err(id, "render_failed", format!("{err:#}")),
    };
    let expected = pixels as usize * 3;
    if frame.rgb.len() != expected {
        return IpcResponse::err(
            id,
            "internal_error",
            format!(
                "renderer returned {} RGB bytes, expected {expected}",
                frame.rgb.len()
            ),
        );
    }
    IpcResponse::success(
        id,
        json!({
            "width": width,
            "height": height,
            "timeSeconds": time,
            "stage": stage,
            "format": "rgb24",
            "encoding": "base64",
            "bytes": base64_encode(&frame.rgb),
        }),
    )
}

/// Map the native export phase onto the shared TypeScript `ExportPhase` names.
fn ui_export_phase(phase: crate::export_progress::ExportPhase) -> &'static str {
    use crate::export_progress::ExportPhase as P;
    match phase {
        P::Preparing | P::Validating | P::Compiling => "preparation",
        P::AudioMixing | P::AudioEncoding => "audio-encoding",
        P::Rendering => "rendering",
        P::Finalizing => "finalization",
        P::Complete => "completed",
    }
}

/// Native file dialog for a chart path, export output, or engine/resource bundle.
/// The chosen path never leaves Rust: the WebView receives an opaque token.
fn pick_path(state: &Arc<Mutex<DesktopUiState>>, id: u64, params: &Value) -> IpcResponse {
    let purpose = params.get("purpose").and_then(Value::as_str).unwrap_or("");
    // Dialogs run before the state lock is taken so the export thread is never blocked.
    let picked: Option<PathBuf> = match purpose {
        "level" => rfd::FileDialog::new()
            .set_title("Select chart level")
            .add_filter("All files", &["*"])
            .pick_file(),
        "engine" => rfd::FileDialog::new()
            .set_title("Select Sonolus engine")
            .add_filter("All files", &["*"])
            .pick_file(),
        "resources" => rfd::FileDialog::new()
            .set_title("Select Sonolus resources")
            .add_filter("All files", &["*"])
            .pick_file(),
        "output" => rfd::FileDialog::new()
            .set_title("Choose export output")
            .add_filter("MP4 video", &["mp4"])
            .add_filter("WebM video", &["webm"])
            .set_file_name("sono-export.mp4")
            .save_file(),
        _ => {
            return IpcResponse::err(
                id,
                "invalid_argument",
                "purpose must be 'level', 'engine', 'resources', or 'output'",
            )
        }
    };
    let Some(path) = picked else {
        return IpcResponse::success(id, json!({ "cancelled": true }));
    };
    let label = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let mut guard = match state.lock() {
        Ok(g) => g,
        Err(_) => return IpcResponse::err(id, "internal_error", "DesktopUiState lock poisoned"),
    };
    let token = guard.issue_token(path);
    IpcResponse::success(
        id,
        json!({ "cancelled": false, "token": token, "label": label, "kind": "path_token" }),
    )
}

/// Load a chart through the native resolver. Paths arrive as `path_token`
/// handles from `pickPath`; the result matches the shared `ChartLoadResult` shape.
fn load_chart_resources(state: &mut DesktopUiState, id: u64, params: &Value) -> IpcResponse {
    let mut candidate = state.config.clone();
    let level = match state.resolve_token(params.get("level").unwrap_or(&Value::Null)) {
        Ok(Some(path)) => path,
        Ok(None) => {
            return IpcResponse::err(
                id,
                "invalid_argument",
                "a level path_token from pickPath is required",
            )
        }
        Err(msg) => return IpcResponse::err(id, "invalid_argument", msg),
    };
    candidate.level = level;
    match state.resolve_token(params.get("engine").unwrap_or(&Value::Null)) {
        Ok(Some(path)) => candidate.engine = path,
        Ok(None) => {}
        Err(msg) => return IpcResponse::err(id, "invalid_argument", msg),
    }
    match state.resolve_token(params.get("resources").unwrap_or(&Value::Null)) {
        Ok(Some(path)) => candidate.resources = path,
        Ok(None) => {}
        Err(msg) => return IpcResponse::err(id, "invalid_argument", msg),
    }
    let resolved = match state.service.resolve_chart(&candidate) {
        Ok(r) => r,
        Err(err) => return IpcResponse::err(id, "invalid_argument", format!("{err:#}")),
    };
    state.config.level = resolved.level_path.clone();
    state.config.engine = resolved.engine_path.clone();
    state.config.resources = candidate.resources.clone();
    let chart_id = resolved
        .level_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "desktop-chart".to_string());
    let mut warnings = resolved.warnings.clone();
    // The desktop loader does not probe the chart schedule end, so duration stays 0 (unknown).
    warnings
        .push("durationSeconds is not probed on desktop; set the export duration manually".into());
    let md = &resolved.metadata;
    IpcResponse::success(
        id,
        json!({
            "chartId": chart_id,
            "durationSeconds": 0.0,
            "title": md.title,
            "artists": md.artists,
            "author": md.author,
            "difficulty": md.difficulty,
            "level": md.level,
            "warnings": warnings,
        }),
    )
}

/// Start a native export. Progress, completion, cancellation, and errors are
/// pushed to the WebView as `kind: "event"` envelopes through `sink`.
fn submit_export(
    state_ref: &mut DesktopUiState,
    shared: &Arc<Mutex<DesktopUiState>>,
    sink: &EventSink,
    id: u64,
    params: &Value,
) -> IpcResponse {
    if state_ref.config.level.as_os_str().is_empty() {
        // A malformed config is reported as such even before a chart is loaded.
        if let Some(raw) = params.get("config").filter(|raw| !raw.is_null()) {
            let checked = serde_json::from_value::<crate::render::RenderConfig>(raw.clone())
                .map_err(anyhow::Error::from)
                .and_then(|config| state_ref.service.validate_export(&config));
            if let Err(err) = checked {
                return IpcResponse::err(
                    id,
                    "invalid_argument",
                    format!("invalid export config: {err:#}"),
                );
            }
        }
        return IpcResponse::err(id, "not_loaded", "load a chart before exporting");
    }
    let mut config: crate::render::RenderConfig = match params.get("config") {
        Some(raw) if !raw.is_null() => match serde_json::from_value(raw.clone()) {
            Ok(c) => c,
            Err(err) => {
                return IpcResponse::err(
                    id,
                    "invalid_argument",
                    format!("invalid export config: {err}"),
                )
            }
        },
        _ => state_ref.config.clone(),
    };
    // Chart paths belong to the native loader; the WebView cannot override them.
    config.level = state_ref.config.level.clone();
    config.engine = state_ref.config.engine.clone();
    config.resources = state_ref.config.resources.clone();
    match state_ref.resolve_token(params.get("output").unwrap_or(&Value::Null)) {
        Ok(Some(path)) => config.output = Some(path),
        Ok(None) => {
            return IpcResponse::err(
                id,
                "invalid_argument",
                "an output path_token from pickPath is required",
            )
        }
        Err(msg) => return IpcResponse::err(id, "invalid_argument", msg),
    }
    if let Err(err) = state_ref.service.validate_export(&config) {
        return IpcResponse::err(id, "invalid_argument", format!("{err:#}"));
    }

    let job_id = format!("export-{}", state_ref.next_job_id);
    state_ref.next_job_id = state_ref.next_job_id.saturating_add(1);
    let control = crate::export_control::ExportControl::default();
    state_ref
        .active_exports
        .insert(job_id.clone(), control.clone());
    let fps = f64::from(config.fps.max(1));
    sink(event_envelope(json!({
        "event": "started",
        "jobId": job_id,
        "width": config.width,
        "height": config.height,
        "fps": config.fps,
    })));

    let completed = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let progress_sink = Arc::clone(sink);
    let progress_job = job_id.clone();
    let progress_completed = Arc::clone(&completed);
    let progress_cb: crate::export_progress::ProgressSink =
        Box::new(move |p: crate::export_progress::ExportProgress| {
            progress_completed.store(p.completed_frames, std::sync::atomic::Ordering::Relaxed);
            progress_sink(event_envelope(json!({
                "event": "progress",
                "jobId": progress_job,
                "phase": ui_export_phase(p.phase),
                "completedFrames": p.completed_frames,
                "totalFrames": p.total_frames.unwrap_or(0),
                "percentage": p.percentage.unwrap_or(0.0),
                "elapsedSeconds": p.elapsed_seconds,
                "framesPerSecond": p.frames_per_second.unwrap_or(0.0),
                "etaSeconds": p.eta_seconds,
            })));
        });

    let thread_sink = Arc::clone(sink);
    let cleanup_state = Arc::clone(shared);
    let thread_job_id = job_id.clone();
    let thread_control = control.clone();
    std::thread::spawn(move || {
        let result =
            crate::video_export::export_config_controlled(&config, progress_cb, control.clone());
        if let Ok(mut g) = cleanup_state.lock() {
            g.active_exports.remove(&thread_job_id);
        }
        let submitted = completed.load(std::sync::atomic::Ordering::Relaxed);
        let event = if thread_control.is_cancelled() {
            json!({ "event": "cancelled", "jobId": thread_job_id, "completedFrames": submitted })
        } else {
            match result {
                Ok(_) => json!({
                    "event": "completed",
                    "jobId": thread_job_id,
                    "submittedFrames": submitted,
                    "durationSeconds": submitted as f64 / fps,
                }),
                Err(err) => {
                    log::warn!("Background export {thread_job_id} failed: {err:#}");
                    json!({
                        "event": "error",
                        "jobId": thread_job_id,
                        "error": {
                            "code": "render_failed",
                            "message": format!("{err:#}"),
                            "recoverable": false,
                        },
                    })
                }
            }
        };
        thread_sink(event_envelope(event));
    });
    IpcResponse::success(id, json!({ "jobId": job_id, "status": "started" }))
}

/// Dispatch one validated IPC request against the shared `DesktopUiState`.
/// Responses only; use `dispatch_ipc_with_sink` when export events must be pushed.
#[cfg_attr(not(test), allow(dead_code))]
pub fn dispatch_ipc(state: &Arc<Mutex<DesktopUiState>>, raw: &str) -> IpcResponse {
    let sink: EventSink = Arc::new(|_: String| {});
    dispatch_ipc_with_sink(state, raw, &sink)
}

/// Dispatch one validated IPC request, pushing export events through `sink`.
pub fn dispatch_ipc_with_sink(
    state: &Arc<Mutex<DesktopUiState>>,
    raw: &str,
    sink: &EventSink,
) -> IpcResponse {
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
    if req.method == "pickPath" {
        return pick_path(state, req.id, &req.params);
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
            let loaded = (
                guard.config.level.clone(),
                guard.config.engine.clone(),
                guard.config.resources.clone(),
            );
            guard.config = crate::render::RenderConfig::default();
            (
                guard.config.level,
                guard.config.engine,
                guard.config.resources,
            ) = loaded;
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
            let mut candidate: crate::render::RenderConfig =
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
            // Chart paths are owned by the native loader; a settings payload must not clear them.
            candidate.level = guard.config.level.clone();
            candidate.engine = guard.config.engine.clone();
            candidate.resources = guard.config.resources.clone();
            candidate.output = guard.config.output.clone();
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
        "loadChartResources" => load_chart_resources(&mut guard, req.id, &req.params),
        "captureFrame" => capture_frame(&mut guard, req.id, &req.params),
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
        "submitExport" => submit_export(&mut guard, state, sink, req.id, &req.params),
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

/// Pin the WebView content rectangle to the full host client area (physical px).
fn sync_webview_bounds(webview: &wry::WebView, size: tao::dpi::PhysicalSize<u32>) {
    let bounds = wry::Rect {
        position: wry::dpi::Position::Physical(wry::dpi::PhysicalPosition::new(0, 0)),
        size: wry::dpi::Size::Physical(wry::dpi::PhysicalSize::new(size.width, size.height)),
    };
    if let Err(err) = webview.set_bounds(bounds) {
        log::warn!(
            "Failed to resize WebView to {}x{}: {err}",
            size.width,
            size.height
        );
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
    let ipc_proxy = std::sync::Mutex::new(event_loop.create_proxy());
    // Responses and pushed export events both travel through the event loop proxy.
    let sink: EventSink = Arc::new(move |json: String| {
        if let Ok(proxy) = ipc_proxy.lock() {
            if proxy.send_event(json).is_err() {
                log::warn!("Failed to queue IPC message for WebView event loop");
            }
        }
    });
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
            let response = dispatch_ipc_with_sink(&ipc_service, request.body(), &sink);
            if let Ok(json) = serde_json::to_string(&response) {
                sink(json);
            }
        })
        .with_url(&format!("{TRUSTED_ORIGIN}{RENDERER_ROUTE_PATH}"))
        .build(&window)
        .context("initializing Wry WebView for experimental Svelte UI")?;
    // WebView2 does not reliably track host-window size on every Windows DPI
    // configuration, so the content bounds are pinned explicitly on each resize.
    sync_webview_bounds(&webview, window.inner_size());

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(json) => {
                // Pass the envelope as a JS string literal; `__sonoIpcReceive` parses it.
                let literal = serde_json::to_string(&json).unwrap_or_else(|_| "\"\"".to_string());
                let script = format!("window.__sonoIpcReceive?.({literal});");
                if let Err(err) = webview.evaluate_script(&script) {
                    log::warn!("Failed to deliver IPC response to WebView: {err}");
                }
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(size),
                ..
            } => {
                sync_webview_bounds(&webview, size);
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
        assert!(is_trusted_origin("http://sono.localhost/renderer"));

        assert!(!is_trusted_origin("https://evil.example"));
        assert!(!is_trusted_origin("https://evil.example/sono://localhost"));
        assert!(!is_trusted_origin("file:///etc/passwd"));
        assert!(!is_trusted_origin("javascript:alert(1)"));
        assert!(!is_trusted_origin("http://sono.localhost.evil.example/"));
    }

    #[test]
    fn base64_encode_matches_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(&[0xff, 0xfe, 0x00]), "//4A");
    }

    #[test]
    fn renderer_route_resolves_to_prerendered_html_with_relative_assets() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("_site")).unwrap();
        std::fs::create_dir_all(root.join("_app/immutable/entry")).unwrap();
        let renderer = root.join("_site").join("renderer.html");
        std::fs::write(&renderer, "<html></html>").unwrap();
        std::fs::write(root.join("200.html"), "<html></html>").unwrap();
        let start = root.join("_app/immutable/entry/start.js");
        std::fs::write(&start, "").unwrap();

        // The app URL (`sono://localhost/renderer`, or `http://sono.localhost/renderer`
        // on Windows) must serve the prerendered renderer page, not the SPA fallback.
        assert_eq!(
            resolve_bundled_asset_path(root, RENDERER_ROUTE_PATH),
            Some(renderer.clone())
        );
        assert_eq!(
            resolve_bundled_asset_path(root, "/renderer/"),
            Some(renderer.clone())
        );
        assert_eq!(
            resolve_bundled_asset_path(root, "/_site/renderer"),
            Some(renderer)
        );

        // The page's relative asset URLs (`../_app/...` emitted by paths.relative)
        // resolve against the document directory `/`, i.e. `_app/...` under the root.
        assert_eq!(
            resolve_bundled_asset_path(root, "/_app/immutable/entry/start.js"),
            Some(start)
        );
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
        assert_eq!(capture.error.as_ref().map(|e| e.code), Some("not_loaded"));
        assert_eq!(capture.error.as_ref().map(|e| e.recoverable), Some(false));

        let bad_time = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":62,"method":"captureFrame","params":{"timeSeconds":-1}}"#,
        );
        assert!(!bad_time.ok);
        assert_eq!(bad_time.error.as_ref().map(|e| e.code), Some("not_loaded"));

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

    #[test]
    fn path_tokens_are_opaque_and_unknown_tokens_are_rejected() {
        let (_dir, state) = test_service();
        let mut guard = state.lock().unwrap();
        let token = guard.issue_token(PathBuf::from("chart.json"));
        assert!(token.starts_with("path-"));
        let handle = json!({ "kind": "path_token", "token": token });
        assert_eq!(
            guard.resolve_token(&handle).unwrap(),
            Some(PathBuf::from("chart.json"))
        );
        assert_eq!(guard.resolve_token(&Value::Null).unwrap(), None);
        assert!(guard
            .resolve_token(&json!({ "kind": "path_token", "token": "path-999" }))
            .is_err());
        // A raw string path from the WebView is never accepted as a handle.
        assert!(guard.resolve_token(&json!("C:/Users/secret.json")).is_err());
    }

    #[test]
    fn event_envelope_matches_desktop_ipc_event_shape() {
        let raw = event_envelope(
            json!({ "event": "cancelled", "jobId": "export-1", "completedFrames": 3 }),
        );
        let value: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["kind"], "event");
        assert_eq!(value["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(value["event"]["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(value["event"]["event"], "cancelled");
        assert_eq!(value["event"]["jobId"], "export-1");
    }

    #[test]
    fn pick_path_and_export_reject_invalid_requests_without_dialogs() {
        let (_dir, state) = test_service();
        let bad_purpose = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":80,"method":"pickPath","params":{"purpose":"bogus"}}"#,
        );
        assert!(!bad_purpose.ok);
        assert_eq!(
            bad_purpose.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );

        let export_unloaded = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":81,"method":"submitExport","params":{}}"#,
        );
        assert!(!export_unloaded.ok);
        assert_eq!(
            export_unloaded.error.as_ref().map(|e| e.code),
            Some("not_loaded")
        );

        let load_bad_token = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":82,"method":"loadChartResources","params":{"level":"C:/chart.json"}}"#,
        );
        assert!(!load_bad_token.ok);
        assert_eq!(
            load_bad_token.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
    }
}
