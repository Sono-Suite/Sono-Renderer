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
    /// Tokens issued by `pickPath('output')`. Each one authorises exactly one
    /// export submission; it is consumed on success so a later export to the same
    /// file needs a new save dialog (and its overwrite prompt).
    pub output_tokens: std::collections::HashSet<String>,
    pub next_token_id: u64,
    /// Runs one export on the background thread started by `submitExport`.
    /// Production uses `run_export_production`; tests inject a stub so the
    /// submit path (token consumption, job events) runs without encoding.
    pub export_runner: ExportRunner,
    /// Background-music file of the loaded chart (from the native resource resolver).
    pub chart_bgm: Option<PathBuf>,
    /// Whether `previewPlay` may start background-music preview audio.
    pub preview_audio_enabled: bool,
    /// Running preview audio; dropped (stopped) on pause, seek, dispose and settings changes.
    pub preview_audio: Option<crate::svelte_preview_audio::PreviewAudio>,
}

/// Background export entry point: config, progress sink and cancel control.
pub type ExportRunner = fn(
    &crate::render::RenderConfig,
    crate::export_progress::ProgressSink,
    crate::export_control::ExportControl,
) -> anyhow::Result<()>;

fn run_export_production(
    config: &crate::render::RenderConfig,
    sink: crate::export_progress::ProgressSink,
    control: crate::export_control::ExportControl,
) -> anyhow::Result<()> {
    crate::video_export::export_config_controlled(config, sink, control).map(|_| ())
}

impl DesktopUiState {
    pub fn new(service: AppService) -> Self {
        Self {
            service,
            config: crate::render::RenderConfig::default(),
            active_exports: std::collections::HashMap::new(),
            next_job_id: 1,
            path_tokens: std::collections::HashMap::new(),
            output_tokens: std::collections::HashSet::new(),
            next_token_id: 1,
            export_runner: run_export_production,
            chart_bgm: None,
            preview_audio_enabled: true,
            preview_audio: None,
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

/// Start background-music preview at the current preview position, or report why not.
/// Preview audio is best-effort: a failure never blocks the preview itself.
fn start_preview_audio(state: &mut DesktopUiState) -> Value {
    if let Some(audio) = state.preview_audio.as_ref() {
        audio.set_playing(true);
        return json!({ "state": "playing" });
    }
    if !state.preview_audio_enabled {
        return json!({ "state": "off", "message": "preview audio is turned off" });
    }
    let bgm = match crate::svelte_preview_audio::gate(
        true,
        state.config.layers.bgm,
        state.chart_bgm.as_deref(),
        state.config.audio_speed_mode,
    ) {
        Ok(path) => path,
        Err(reason) => return json!({ "state": "unavailable", "message": reason }),
    };
    let request = crate::svelte_preview_audio::PreviewAudioRequest {
        bgm,
        start_seconds: state.service.preview_state.current_time_seconds,
        speed: state.config.playback_speed,
        speed_mode: state.config.audio_speed_mode,
        volume: state.config.bgm_volume,
    };
    match crate::svelte_preview_audio::PreviewAudio::start(request) {
        Ok(audio) => {
            state.preview_audio = Some(audio);
            json!({ "state": "playing" })
        }
        Err(err) => json!({ "state": "unavailable", "message": format!("{err:#}") }),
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
        "replay" => rfd::FileDialog::new()
            .set_title("Select Sonolus replay data")
            .add_filter("Replay data", &["gz", "json"])
            .add_filter("All files", &["*"])
            .pick_file(),
        _ => {
            return IpcResponse::err(
                id,
                "invalid_argument",
                "purpose must be 'level', 'engine', 'resources', 'output', or 'replay'",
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
    if purpose == "output" {
        guard.output_tokens.insert(token.clone());
    }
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
    state.chart_bgm = resolved.bgm_path.clone();
    let chart_id = resolved
        .level_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "desktop-chart".to_string());
    let mut warnings = resolved.warnings.clone();
    // Unknown duration stays 0 with a warning; the shell then requires a manual value.
    let duration_seconds = match crate::video_export::probe_chart_duration(&state.config) {
        Ok(seconds) if seconds.is_finite() && seconds >= 0.0 => seconds,
        Ok(_) => {
            warnings.push("durationSeconds is not finite; set the export duration manually".into());
            0.0
        }
        Err(err) => {
            warnings.push(format!(
                "durationSeconds could not be probed ({err:#}); set the export duration manually"
            ));
            0.0
        }
    };
    let md = &resolved.metadata;
    IpcResponse::success(
        id,
        json!({
            "chartId": chart_id,
            "durationSeconds": duration_seconds,
            "title": md.title,
            "artists": md.artists,
            "author": md.author,
            "difficulty": md.difficulty,
            "level": md.level,
            "warnings": warnings,
        }),
    )
}

/// Keys whose values are filesystem paths (or path-bearing maps). The WebView
/// only ever receives these redacted; native code keeps the real values.
const REDACTED_KEYS: [&str; 9] = [
    "engine",
    "resources",
    "level",
    "music",
    "mv",
    "output",
    "assets",
    "fonts",
    "resource_overrides",
];
/// Substrings that mark a key as path-bearing (`cover_path`, `events_file`, `asset_root`, ...).
const REDACTED_KEY_FRAGMENTS: [&str; 4] = ["path", "file", "root", "pack"];

/// Serialize a native configuration for the WebView with every path removed.
fn redacted_config_json(config: &crate::render::RenderConfig) -> Value {
    let mut value = serde_json::to_value(config).unwrap_or_else(|_| json!({}));
    redact_paths(&mut value);
    // The shell reads the current mode from here (the single `WatermarkConfig::mode`
    // mapping) rather than deriving it from the switches or assuming a default.
    if let Some(watermark) = value.get_mut("watermark").and_then(Value::as_object_mut) {
        watermark.insert("mode".into(), json!(config.watermark.mode().id()));
    }
    value
}

fn redact_paths(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, child) in map.iter_mut() {
                let lower = key.to_ascii_lowercase();
                let fragment = REDACTED_KEY_FRAGMENTS.iter().any(|f| lower.contains(f));
                if fragment || REDACTED_KEYS.contains(&lower.as_str()) {
                    *child = Value::Null;
                } else {
                    redact_paths(child);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(redact_paths),
        _ => {}
    }
}

/// Read an optional field: `Ok(None)` when absent, a typed error when present but wrong.
fn optional_field<'a, T>(
    params: &'a Value,
    key: &str,
    expected: &str,
    read: impl FnOnce(&'a Value) -> Option<T>,
) -> std::result::Result<Option<T>, String> {
    match params.get(key) {
        None => Ok(None),
        Some(value) => read(value)
            .map(Some)
            .ok_or_else(|| format!("{key} must be {expected}")),
    }
}

/// Apply a camelCase `RenderConfigPayload` onto the native configuration.
/// Only the fields the shell sends are touched: chart paths, replay and
/// watermark assets, presentation and HUD layout keep their native values.
fn apply_settings_payload(
    config: &mut crate::render::RenderConfig,
    params: &Value,
) -> std::result::Result<(), String> {
    if !params.is_object() {
        return Err("settings payload must be an object".into());
    }
    let u32_field = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
    let f64_field = |v: &Value| v.as_f64().filter(|n| n.is_finite());
    if let Some(v) = optional_field(params, "width", "an integer", u32_field)? {
        config.width = v;
    }
    if let Some(v) = optional_field(params, "height", "an integer", u32_field)? {
        config.height = v;
    }
    if let Some(v) = optional_field(params, "fps", "an integer", u32_field)? {
        config.fps = v;
    }
    if let Some(v) = optional_field(params, "videoCrf", "an integer", |v| {
        v.as_u64().and_then(|n| u8::try_from(n).ok())
    })? {
        config.video_crf = v;
    }
    if let Some(v) = optional_field(params, "startTime", "a finite number", f64_field)? {
        config.start_time = v;
    }
    if let Some(v) = optional_field(params, "duration", "a finite number", f64_field)? {
        config.duration = v;
    }
    if let Some(v) = optional_field(params, "playbackSpeed", "a finite number", f64_field)? {
        config.playback_speed = v;
    }
    if let Some(v) = optional_field(params, "bgmVolume", "a finite number", f64_field)? {
        config.bgm_volume = v;
    }
    if let Some(v) = optional_field(params, "sfxVolume", "a finite number", f64_field)? {
        config.sfx_volume = v;
    }
    if let Some(v) = optional_field(params, "mvBackground", "a finite number", f64_field)? {
        config.mv_background = v;
    }
    let bool_field = |v: &Value| v.as_bool();
    if let Some(v) = optional_field(params, "wholeChart", "a boolean", bool_field)? {
        config.whole_chart = v;
    }
    if let Some(v) = optional_field(params, "mvEnabled", "a boolean", bool_field)? {
        config.mv_enabled = v;
    }
    if let Some(v) = optional_field(params, "hwMvDecode", "a boolean", bool_field)? {
        config.hw_mv_decode = v;
    }
    if let Some(v) = optional_field(params, "hwVideoEncode", "a boolean", bool_field)? {
        config.hw_video_encode = v;
    }
    if let Some(v) = optional_field(params, "experimentalVmEnabled", "a boolean", bool_field)? {
        config.experimental_vm_enabled = v;
    }
    // Enum fields reuse the enums' own serde names (`cpu`, `kebab-case`, `hud_render_mode`).
    if let Some(v) = optional_field(params, "backend", "a backend name", |v| {
        serde_json::from_value(v.clone()).ok()
    })? {
        config.backend = v;
    }
    if let Some(v) = optional_field(params, "executionMode", "an execution mode", |v| {
        serde_json::from_value(v.clone()).ok()
    })? {
        config.execution_mode = v;
    }
    if let Some(v) = optional_field(params, "audioSpeedMode", "an audio speed mode", |v| {
        serde_json::from_value(v.clone()).ok()
    })? {
        config.audio_speed_mode = v;
    }
    if let Some(v) = optional_field(params, "hudMode", "a HUD mode", |v| {
        serde_json::from_value(v.clone()).ok()
    })? {
        config.ui.hud_render_mode = v;
    }
    Ok(())
}

/// Keep native-only path and asset state when a configuration is replaced
/// wholesale (profile application). Chart selection and output stay in Rust.
fn preserve_native_paths(
    next: &mut crate::render::RenderConfig,
    current: &crate::render::RenderConfig,
) {
    next.level = current.level.clone();
    next.engine = current.engine.clone();
    next.resources = current.resources.clone();
    next.output = current.output.clone();
}

/// True when `output` names the same file as an input the export reads (chart level,
/// engine, resources or replay data). Compares canonical paths when both exist.
fn output_collides_with_input(config: &crate::render::RenderConfig, output: &Path) -> bool {
    let inputs = [
        Some(config.level.as_path()),
        Some(config.engine.as_path()),
        Some(config.resources.as_path()),
        config.replay_touch.replay_path.as_deref(),
    ];
    inputs.into_iter().flatten().any(|input| {
        if input.as_os_str().is_empty() {
            return false;
        }
        match (std::fs::canonicalize(input), std::fs::canonicalize(output)) {
            (Ok(a), Ok(b)) => a == b,
            _ => input == output,
        }
    })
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
    // The payload is the camelCase shell settings; native state supplies everything else
    // (presentation, watermark, replay, profiles and all chart/asset paths).
    let mut config = state_ref.config.clone();
    if let Some(raw) = params.get("config").filter(|raw| !raw.is_null()) {
        if let Err(msg) = apply_settings_payload(&mut config, raw) {
            return IpcResponse::err(
                id,
                "invalid_argument",
                format!("invalid export config: {msg}"),
            );
        }
    }
    // Chart paths belong to the native loader; the WebView cannot override them.
    config.level = state_ref.config.level.clone();
    config.engine = state_ref.config.engine.clone();
    config.resources = state_ref.config.resources.clone();
    let output_token = params
        .get("output")
        .and_then(|raw| raw.get("token"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    match state_ref.resolve_token(params.get("output").unwrap_or(&Value::Null)) {
        Ok(Some(path)) => {
            if !state_ref.output_tokens.contains(&output_token) {
                return IpcResponse::err(
                    id,
                    "invalid_argument",
                    "output must be a path_token from a new pickPath('output') choice; each choice is used for one export",
                );
            }
            if output_collides_with_input(&state_ref.config, &path) {
                return IpcResponse::err(
                    id,
                    "invalid_argument",
                    "export output must not be the chart, engine, resources or replay file",
                );
            }
            config.output = Some(path);
        }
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
    // Consume the output choice: it authorised this export only.
    state_ref.output_tokens.remove(&output_token);
    state_ref.path_tokens.remove(&output_token);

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
    let runner = state_ref.export_runner;
    std::thread::spawn(move || {
        let result = runner(&config, progress_cb, control.clone());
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

/// Chart acquisition step. Production passes `app_service::acquire_chart_outcome`;
/// tests pass a local stub so no network is used.
type AcquireFn = fn(
    &str,
    Option<&str>,
    &Path,
    bool,
) -> anyhow::Result<crate::app_service::ChartAcquisitionOutcome>;

static ACQUISITION_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Directory for an acquired chart: the request's `destDir`, else the user data root.
fn acquire_dest_dir(params: &Value, chart_id: &str) -> PathBuf {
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
    params
        .get("destDir")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            crate::store_paths::user_data_root()
                .join("acquired-charts")
                .join(sanitized_id)
        })
}

/// IPC result for an acquisition. Acquired files become path tokens (level, bgm,
/// cover, infoJson); raw paths never cross IPC. Takes the state lock only briefly.
fn acquired_chart_result(
    state: &Arc<Mutex<DesktopUiState>>,
    outcome: &crate::app_service::ChartAcquisitionOutcome,
) -> Result<Value, String> {
    let mut guard = state
        .lock()
        .map_err(|_| "DesktopUiState lock poisoned".to_owned())?;
    let tokens = outcome.paths.as_ref().map(|paths| {
        let entries = [
            ("level", Some(paths.level_data_path.clone())),
            ("bgm", paths.bgm_path.clone()),
            ("cover", paths.cover_path.clone()),
            ("infoJson", Some(paths.info_json_path.clone())),
        ];
        let mut map = serde_json::Map::new();
        for (key, path) in entries {
            let Some(path) = path else { continue };
            let label = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let token = guard.issue_token(path);
            map.insert(
                key.to_owned(),
                json!({ "kind": "path_token", "token": token, "label": label }),
            );
        }
        Value::Object(map)
    });
    drop(guard);
    let mut value = serde_json::to_value(outcome).map_err(|err| err.to_string())?;
    if let Some(obj) = value.as_object_mut() {
        obj.remove("paths");
        if let Some(tokens) = tokens {
            obj.insert("paths".to_owned(), tokens);
        }
    }
    Ok(value)
}

/// Start `acquireChart`. Without `fetch` the outcome is returned at once (no network).
/// With `fetch` the download runs on a worker thread that never holds the state lock;
/// the result is pushed as an `acquireChart` event carrying `acquisitionId`. Downloads
/// are bounded by the acquisition timeouts in `chart_acquisition`.
fn start_acquire_chart(
    state: &Arc<Mutex<DesktopUiState>>,
    id: u64,
    params: &Value,
    sink: &EventSink,
    acquire: AcquireFn,
) -> IpcResponse {
    let chart_id = params
        .get("chartId")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    if chart_id.is_empty() {
        return IpcResponse::err(id, "invalid_argument", "chartId must be a non-empty string");
    }
    let instance = params
        .get("instance")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let fetch = params
        .get("fetch")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let dest_dir = acquire_dest_dir(params, &chart_id);
    if !fetch {
        return match acquire(&chart_id, instance.as_deref(), &dest_dir, false) {
            Ok(outcome) => match acquired_chart_result(state, &outcome) {
                Ok(value) => IpcResponse::success(id, value),
                Err(msg) => IpcResponse::err(id, "internal_error", msg),
            },
            Err(err) => IpcResponse::err(id, "invalid_argument", format!("{err:#}")),
        };
    }
    let acquisition_id = format!(
        "acquire-{}",
        ACQUISITION_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let worker_state = Arc::clone(state);
    let worker_sink = Arc::clone(sink);
    let worker_id = acquisition_id.clone();
    std::thread::spawn(move || {
        let event = match acquire(&chart_id, instance.as_deref(), &dest_dir, true) {
            Ok(outcome) => match acquired_chart_result(&worker_state, &outcome) {
                Ok(result) => json!({
                    "event": "acquireChart",
                    "acquisitionId": worker_id,
                    "ok": true,
                    "result": result,
                }),
                Err(msg) => json!({
                    "event": "acquireChart",
                    "acquisitionId": worker_id,
                    "ok": false,
                    "error": { "code": "internal_error", "message": msg, "recoverable": true },
                }),
            },
            Err(err) => json!({
                "event": "acquireChart",
                "acquisitionId": worker_id,
                "ok": false,
                "error": { "code": "io_error", "message": format!("{err:#}"), "recoverable": true },
            }),
        };
        worker_sink(event_envelope(event));
    });
    IpcResponse::success(
        id,
        json!({ "acquisitionId": acquisition_id, "status": "started" }),
    )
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
    if req.method == "acquireChart" {
        return start_acquire_chart(
            state,
            req.id,
            &req.params,
            sink,
            crate::app_service::acquire_chart_outcome,
        );
    }
    let mut guard = match state.lock() {
        Ok(g) => g,
        Err(_) => {
            return IpcResponse::err(req.id, "internal_error", "DesktopUiState lock poisoned")
        }
    };
    // Any change that makes running preview audio stale stops it first. previewSeek is
    // deliberately absent: the playback loop seeks every frame, and a user seek always
    // pauses first (which stops the audio).
    if matches!(
        req.method.as_str(),
        "previewPause" | "previewDispose" | "setSettings" | "applyProfile" | "loadChartResources"
    ) {
        guard.preview_audio = None;
    }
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
        "getSettings" => IpcResponse::success(req.id, redacted_config_json(&guard.config)),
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
            IpcResponse::success(req.id, redacted_config_json(&guard.config))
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
        "previewPlay" => {
            let snapshot = guard.service.preview_set_playing(true).clone();
            let audio = if snapshot.playing {
                start_preview_audio(&mut guard)
            } else {
                json!({ "state": "unavailable", "message": "preview is not initialized" })
            };
            match serde_json::to_value(snapshot) {
                Ok(mut v) => {
                    v["audio"] = audio;
                    IpcResponse::success(req.id, v)
                }
                Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
            }
        }
        "setPreviewAudio" => match req.params.get("enabled").and_then(Value::as_bool) {
            Some(enabled) => {
                guard.preview_audio_enabled = enabled;
                if !enabled {
                    guard.preview_audio = None;
                }
                IpcResponse::success(req.id, json!({ "enabled": enabled }))
            }
            None => IpcResponse::err(req.id, "invalid_argument", "enabled must be a boolean"),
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
        "setSettings" => {
            // Field-wise merge onto native state: a settings payload never replaces
            // presentation, watermark, replay, UI layout or any path-bearing field.
            let mut candidate = guard.config.clone();
            if let Err(msg) = apply_settings_payload(&mut candidate, &req.params) {
                return IpcResponse::err(
                    req.id,
                    "invalid_argument",
                    format!("invalid settings: {msg}"),
                );
            }
            if let Err(err) = guard.service.validate_export(&candidate) {
                return IpcResponse::err(req.id, "invalid_argument", format!("{err:#}"));
            }
            guard.config = candidate;
            IpcResponse::success(req.id, json!({ "updated": true }))
        }
        "setWatermark" => {
            // Shell summary (`WatermarkConfigSummary`). The attribution literal, its
            // font, and asset/font paths stay native. `mode` selects one of the four
            // renderer modes through `WatermarkMode`, the single mapping shared with
            // the CLI and browser. `enabled` and `showAttribution` remain available
            // for callers that set the individual switches.
            let mut candidate = guard.config.watermark.clone();
            match optional_field(&req.params, "mode", "a watermark mode string", Value::as_str) {
                Ok(Some(mode)) => match crate::watermark::WatermarkMode::parse(mode) {
                    Some(mode) => candidate.set_mode(mode),
                    None => {
                        return IpcResponse::err(
                            req.id,
                            "invalid_argument",
                            format!("mode must be one of default, custom_with_default, custom_only, none; got {mode:?}"),
                        )
                    }
                },
                Ok(None) => {}
                Err(msg) => return IpcResponse::err(req.id, "invalid_argument", msg),
            }
            match optional_field(&req.params, "enabled", "a boolean", Value::as_bool) {
                Ok(Some(enabled)) => candidate.enabled = enabled,
                Ok(None) => {}
                Err(msg) => return IpcResponse::err(req.id, "invalid_argument", msg),
            }
            match optional_field(&req.params, "showAttribution", "a boolean", Value::as_bool) {
                Ok(Some(show)) => candidate.attribution.enabled = show,
                Ok(None) => {}
                Err(msg) => return IpcResponse::err(req.id, "invalid_argument", msg),
            }
            match optional_field(&req.params, "text", "a string", Value::as_str) {
                Ok(Some(text)) => {
                    candidate.moving.content = crate::watermark::WatermarkContent::Text {
                        text: text.to_owned(),
                    }
                }
                Ok(None) => {}
                Err(msg) => return IpcResponse::err(req.id, "invalid_argument", msg),
            }
            match optional_field(&req.params, "opacity", "a finite number", |v| {
                v.as_f64().filter(|n| n.is_finite())
            }) {
                Ok(Some(opacity)) => candidate.attribution.opacity = opacity,
                Ok(None) => {}
                Err(msg) => return IpcResponse::err(req.id, "invalid_argument", msg),
            }
            if let Err(err) = candidate.validate() {
                return IpcResponse::err(req.id, "invalid_argument", format!("{err:#}"));
            }
            guard.config.watermark = candidate;
            IpcResponse::success(req.id, json!({ "updated": true }))
        }
        "setPresentation" => {
            let mut candidate: crate::chart_presentation::ChartPresentationConfig =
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
            // Cover and asset-pack files are native-selected, never WebView-supplied paths.
            candidate.metadata_overrides.cover_path = guard
                .config
                .presentation
                .metadata_overrides
                .cover_path
                .clone();
            candidate.style.asset_pack_path =
                guard.config.presentation.style.asset_pack_path.clone();
            if let Err(err) = candidate.validate() {
                return IpcResponse::err(req.id, "invalid_argument", format!("{err:#}"));
            }
            guard.config.presentation = candidate;
            IpcResponse::success(req.id, json!({ "updated": true }))
        }
        "setReplayTouch" => {
            // `replayPath` is a pickPath token (purpose "replay"), or null to clear it.
            let mut candidate = guard.config.replay_touch.clone();
            let fields = (
                optional_field(&req.params, "enabled", "a boolean", Value::as_bool),
                optional_field(&req.params, "opacity", "a finite number", |v| {
                    v.as_f64().filter(|n| n.is_finite())
                }),
                optional_field(&req.params, "radius", "a finite number", |v| {
                    v.as_f64().filter(|n| n.is_finite())
                }),
                optional_field(&req.params, "thickness", "a finite number", |v| {
                    v.as_f64().filter(|n| n.is_finite())
                }),
            );
            let (enabled, opacity, radius, thickness) = match fields {
                (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
                (Err(msg), ..) | (_, Err(msg), ..) | (_, _, Err(msg), _) | (_, _, _, Err(msg)) => {
                    return IpcResponse::err(req.id, "invalid_argument", msg)
                }
            };
            if let Some(v) = enabled {
                candidate.enabled = v;
            }
            if let Some(v) = opacity {
                candidate.opacity = v;
            }
            if let Some(v) = radius {
                candidate.radius = v;
            }
            if let Some(v) = thickness {
                candidate.thickness = v;
            }
            match req.params.get("replayPath") {
                None => {}
                Some(Value::Null) => candidate.replay_path = None,
                Some(raw) => match guard.resolve_token(raw) {
                    Ok(path) => candidate.replay_path = path,
                    Err(msg) => return IpcResponse::err(req.id, "invalid_argument", msg),
                },
            }
            if let Err(err) = candidate.validate() {
                return IpcResponse::err(req.id, "invalid_argument", format!("{err:#}"));
            }
            if candidate.enabled {
                if let Err(err) = crate::replay_touch::load_replay_touch_track(&candidate) {
                    return IpcResponse::err(req.id, "invalid_argument", format!("{err:#}"));
                }
            }
            guard.config.replay_touch = candidate;
            IpcResponse::success(req.id, json!({ "updated": true }))
        }
        "applyProfile" => {
            let selector = req
                .params
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if selector.is_empty() {
                return IpcResponse::err(
                    req.id,
                    "invalid_argument",
                    "profile id must not be empty",
                );
            }
            match crate::config_profiles::ConfigProfileManager::open_default()
                .and_then(|mgr| mgr.get(selector))
            {
                Ok(profile) => {
                    let mut next = profile.config;
                    preserve_native_paths(&mut next, &guard.config);
                    if let Err(err) = guard.service.validate_export(&next) {
                        return IpcResponse::err(req.id, "invalid_argument", format!("{err:#}"));
                    }
                    guard.config = next;
                    IpcResponse::success(
                        req.id,
                        json!({ "applied": true, "id": profile.id, "name": profile.name }),
                    )
                }
                Err(err) => IpcResponse::err(req.id, "not_found", format!("{err:#}")),
            }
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
                        json!({
                            "id": p.id,
                            "name": p.name,
                            "updatedUnixTimeMs": p.updated_unix_time_ms.to_string(),
                            "config": redacted_config_json(&p.config),
                        })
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
            // Profiles always capture the native configuration. A WebView-supplied
            // config could carry arbitrary asset paths into the profile store.
            if req.params.get("config").is_some_and(|raw| !raw.is_null()) {
                return IpcResponse::err(
                    req.id,
                    "invalid_argument",
                    "saveProfile saves the native configuration; send only a name",
                );
            }
            let config = guard.config.clone();
            match crate::config_profiles::ConfigProfileManager::open_default()
                .and_then(|mgr| mgr.create(name, config))
            {
                Ok(profile) => IpcResponse::success(
                    req.id,
                    json!({
                        "id": profile.id,
                        "name": profile.name,
                        "updatedUnixTimeMs": profile.updated_unix_time_ms.to_string(),
                        "config": redacted_config_json(&profile.config),
                    }),
                ),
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

        // Without fetch there are no acquired files, so no paths or tokens are returned.
        let acquire_no_fetch = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":42,"method":"acquireChart","params":{"chartId":"sekai-best-123","fetch":false}}"#,
        );
        assert!(acquire_no_fetch.ok);
        assert_eq!(
            acquire_no_fetch
                .result
                .as_ref()
                .map(|v| v.get("paths").is_none()),
            Some(true)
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

    #[test]
    fn export_output_choice_is_single_use_and_never_an_input() {
        let (dir, state) = test_service();
        let level = dir.path().join("level.json");
        std::fs::write(&level, b"{}").expect("write level");
        {
            let mut guard = state.lock().unwrap();
            guard.config.level = level.clone();
            guard.config.engine = dir.path().join("engine");
            guard.config.resources = dir.path().join("resources");
        }
        // A level token is not an output choice, even though it is a valid token.
        let level_token = state.lock().unwrap().issue_token(level.clone());
        let level_as_output = ipc(
            &state,
            90,
            "submitExport",
            &format!(r#"{{"output":{{"kind":"path_token","token":"{level_token}"}}}}"#),
        );
        assert!(!level_as_output.ok);
        assert_eq!(
            level_as_output.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );

        // An output choice that names the chart is refused and not consumed as a success.
        let input_choice = {
            let mut guard = state.lock().unwrap();
            let token = guard.issue_token(level.clone());
            guard.output_tokens.insert(token.clone());
            token
        };
        let collides = ipc(
            &state,
            91,
            "submitExport",
            &format!(r#"{{"output":{{"kind":"path_token","token":"{input_choice}"}}}}"#),
        );
        assert!(!collides.ok);
        assert_eq!(
            collides.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        assert!(collides
            .error
            .as_ref()
            .is_some_and(|e| e.message.contains("must not be the chart")));

        // A rejected submission (invalid settings) keeps the choice for a corrected retry.
        let output_choice = {
            let mut guard = state.lock().unwrap();
            let token = guard.issue_token(dir.path().join("out.mp4"));
            guard.output_tokens.insert(token.clone());
            token
        };
        let invalid = ipc(
            &state,
            92,
            "submitExport",
            &format!(
                r#"{{"config":{{"width":0}},"output":{{"kind":"path_token","token":"{output_choice}"}}}}"#
            ),
        );
        assert!(!invalid.ok);
        assert_eq!(
            invalid.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        let guard = state.lock().unwrap();
        assert!(guard.output_tokens.contains(&output_choice));
        assert!(guard.path_tokens.contains_key(&output_choice));
    }

    static STUB_EXPORT_CALLS: std::sync::atomic::AtomicUsize =
        std::sync::atomic::AtomicUsize::new(0);

    /// Export stand-in: counts launches and returns at once, so no encode runs.
    fn counting_export_stub(
        _config: &crate::render::RenderConfig,
        _sink: crate::export_progress::ProgressSink,
        _control: crate::export_control::ExportControl,
    ) -> anyhow::Result<()> {
        STUB_EXPORT_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    #[test]
    fn successful_submit_consumes_the_output_choice() {
        use std::sync::atomic::Ordering::SeqCst;
        let (dir, state) = test_service();
        let level = dir.path().join("level.json");
        std::fs::write(&level, b"{}").expect("write level");
        {
            let mut guard = state.lock().unwrap();
            guard.config.level = level.clone();
            guard.config.engine = dir.path().join("engine");
            guard.config.resources = dir.path().join("resources");
            guard.export_runner = counting_export_stub;
        }
        let token = {
            let mut guard = state.lock().unwrap();
            let token = guard.issue_token(dir.path().join("out.mp4"));
            guard.output_tokens.insert(token.clone());
            token
        };
        let params = format!(r#"{{"output":{{"kind":"path_token","token":"{token}"}}}}"#);
        let before = STUB_EXPORT_CALLS.load(SeqCst);

        // A successful submission launches the (stubbed) export once and consumes the choice.
        let submitted = ipc(&state, 100, "submitExport", &params);
        assert!(submitted.ok, "submit failed: {:?}", submitted.error);
        {
            let guard = state.lock().unwrap();
            assert!(!guard.output_tokens.contains(&token));
            assert!(!guard.path_tokens.contains_key(&token));
        }
        // The runner executes on a background thread; wait (bounded) for its launch.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while STUB_EXPORT_CALLS.load(SeqCst) < before + 1 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(STUB_EXPORT_CALLS.load(SeqCst), before + 1);

        // Reusing the consumed token is refused, so no second export starts without a new dialog.
        let reused = ipc(&state, 101, "submitExport", &params);
        assert!(!reused.ok);
        assert_eq!(
            reused.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert_eq!(STUB_EXPORT_CALLS.load(SeqCst), before + 1);
    }

    static STUB_ENTERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static STUB_RELEASE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// Local stand-in for a slow download: holds until released (bounded), no network.
    fn blocking_acquire_stub(
        _chart_id: &str,
        _instance: Option<&str>,
        _dest_dir: &Path,
        _fetch: bool,
    ) -> anyhow::Result<crate::app_service::ChartAcquisitionOutcome> {
        STUB_ENTERED.store(true, std::sync::atomic::Ordering::SeqCst);
        let started = std::time::Instant::now();
        while !STUB_RELEASE.load(std::sync::atomic::Ordering::SeqCst) {
            if started.elapsed() > std::time::Duration::from_secs(10) {
                anyhow::bail!("stub acquisition timed out");
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        anyhow::bail!("stub acquisition finished without network")
    }

    #[test]
    fn acquire_chart_download_does_not_hold_the_state_lock() {
        use std::sync::atomic::Ordering;
        let (_dir, state) = test_service();
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink_events = Arc::clone(&events);
        let sink: EventSink = Arc::new(move |raw: String| {
            sink_events.lock().unwrap().push(raw);
        });

        let started = start_acquire_chart(
            &state,
            70,
            &json!({ "chartId": "sekai-best-123", "fetch": true }),
            &sink,
            blocking_acquire_stub,
        );
        assert!(started.ok);
        let acquisition_id = started
            .result
            .as_ref()
            .and_then(|v| v["acquisitionId"].as_str())
            .expect("acquisition id")
            .to_owned();

        let wait_started = std::time::Instant::now();
        while !STUB_ENTERED.load(Ordering::SeqCst) {
            assert!(
                wait_started.elapsed() < std::time::Duration::from_secs(5),
                "worker never started"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        // While the download is in flight, another IPC call completes.
        let caps = dispatch_ipc(
            &state,
            r#"{"protocolVersion":1,"id":71,"method":"getCapabilities","params":{}}"#,
        );
        assert!(caps.ok);
        assert!(!STUB_RELEASE.load(Ordering::SeqCst));

        STUB_RELEASE.store(true, Ordering::SeqCst);
        let wait_event = std::time::Instant::now();
        loop {
            let found = events
                .lock()
                .unwrap()
                .iter()
                .any(|raw| raw.contains(&acquisition_id) && raw.contains("acquireChart"));
            if found {
                break;
            }
            assert!(
                wait_event.elapsed() < std::time::Duration::from_secs(5),
                "no acquireChart event"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let raw = events
            .lock()
            .unwrap()
            .iter()
            .find(|raw| raw.contains(&acquisition_id))
            .cloned()
            .unwrap();
        let value: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["kind"], "event");
        assert_eq!(value["event"]["ok"], false);
        assert_eq!(value["event"]["error"]["code"], "io_error");
        // The state lock is free again after the acquisition ends.
        assert!(state.lock().is_ok());
    }

    fn ipc(state: &Arc<Mutex<DesktopUiState>>, id: u64, method: &str, params: &str) -> IpcResponse {
        dispatch_ipc(
            state,
            &format!(r#"{{"protocolVersion":1,"id":{id},"method":"{method}","params":{params}}}"#),
        )
    }

    #[test]
    fn settings_payload_merges_camel_case_fields_and_keeps_native_state() {
        let (_dir, state) = test_service();
        {
            let mut guard = state.lock().unwrap();
            guard.config.presentation.enabled = true;
            guard.config.watermark.enabled = true;
            guard.config.level = PathBuf::from("native/level.json");
        }
        let ok = ipc(
            &state,
            90,
            "setSettings",
            r#"{"protocolVersion":1,"backend":"cpu","executionMode":"interpreter","width":1280,"height":720,"fps":30,"startTime":2.5,"duration":12.0,"wholeChart":false,"videoCrf":20,"playbackSpeed":0.5,"audioSpeedMode":"mute","hudMode":"fast","bgmVolume":0.5,"sfxVolume":0.25,"mvEnabled":false,"mvBackground":100,"hwMvDecode":false,"hwVideoEncode":false,"experimentalVmEnabled":false}"#,
        );
        assert!(ok.ok, "{:?}", ok.error);
        {
            let guard = state.lock().unwrap();
            let c = &guard.config;
            assert_eq!((c.width, c.height, c.fps), (1280, 720, 30));
            assert_eq!(
                (c.start_time, c.duration, c.playback_speed),
                (2.5, 12.0, 0.5)
            );
            assert_eq!(
                c.audio_speed_mode,
                crate::export_timeline::AudioSpeedMode::Mute
            );
            assert_eq!(c.ui.hud_render_mode, crate::render_ui::HudRenderMode::Fast);
            assert_eq!((c.bgm_volume, c.sfx_volume), (0.5, 0.25));
            // Native-only state survives a shell settings round trip.
            assert!(c.presentation.enabled);
            assert!(c.watermark.enabled);
            assert_eq!(c.level, PathBuf::from("native/level.json"));
        }

        let bad_type = ipc(&state, 91, "setSettings", r#"{"width":"wide"}"#);
        assert!(!bad_type.ok);
        assert_eq!(
            bad_type.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        assert!(bad_type.error.as_ref().unwrap().message.contains("width"));

        let bad_mode = ipc(&state, 92, "setSettings", r#"{"executionMode":"turbo"}"#);
        assert_eq!(
            bad_mode.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        assert_eq!(state.lock().unwrap().config.width, 1280);
    }

    #[test]
    fn presentation_and_watermark_ipc_keep_paths_and_validate_ranges() {
        let (_dir, state) = test_service();
        let pres = ipc(
            &state,
            100,
            "setPresentation",
            r#"{"enabled":true,"introEnabled":true,"resultsEnabled":false,"intro":{"durationSeconds":0.0},"metadataOverrides":{"coverPath":"C:/secret/cover.png"},"style":{"assetPackPath":"C:/secret/pack"}}"#,
        );
        assert!(pres.ok, "{:?}", pres.error);
        {
            let guard = state.lock().unwrap();
            assert!(guard.config.presentation.enabled);
            assert_eq!(guard.config.presentation.intro.duration_seconds, 0.0);
            assert!(guard
                .config
                .presentation
                .metadata_overrides
                .cover_path
                .is_none());
            assert!(guard.config.presentation.style.asset_pack_path.is_none());
        }

        let wm = ipc(
            &state,
            101,
            "setWatermark",
            r#"{"enabled":false,"opacity":0.5}"#,
        );
        assert!(wm.ok, "{:?}", wm.error);
        {
            let guard = state.lock().unwrap();
            assert!(!guard.config.watermark.enabled);
            assert_eq!(guard.config.watermark.attribution.opacity, 0.5);
        }
        let wm_bad = ipc(&state, 102, "setWatermark", r#"{"opacity":"high"}"#);
        assert_eq!(
            wm_bad.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
    }

    #[test]
    fn set_watermark_ipc_applies_mode_and_custom_text() {
        use crate::watermark::WatermarkMode;
        let (_dir, state) = test_service();

        let custom = ipc(
            &state,
            110,
            "setWatermark",
            r#"{"enabled":true,"mode":"custom_with_default","text":"Shell Mark"}"#,
        );
        assert!(custom.ok, "{:?}", custom.error);
        {
            let guard = state.lock().unwrap();
            assert_eq!(
                guard.config.watermark.mode(),
                WatermarkMode::CustomWithDefault
            );
            assert!(matches!(
                &guard.config.watermark.moving.content,
                crate::watermark::WatermarkContent::Text { text } if text == "Shell Mark"
            ));
        }

        let custom_only = ipc(&state, 111, "setWatermark", r#"{"mode":"custom_only"}"#);
        assert!(custom_only.ok, "{:?}", custom_only.error);
        assert_eq!(
            state.lock().unwrap().config.watermark.mode(),
            WatermarkMode::CustomOnly
        );

        let none = ipc(&state, 112, "setWatermark", r#"{"mode":"none"}"#);
        assert!(none.ok, "{:?}", none.error);
        assert_eq!(
            state.lock().unwrap().config.watermark.mode(),
            WatermarkMode::None
        );

        let bad = ipc(&state, 113, "setWatermark", r#"{"mode":"invisible"}"#);
        assert_eq!(bad.error.as_ref().map(|e| e.code), Some("invalid_argument"));
        assert_eq!(
            state.lock().unwrap().config.watermark.mode(),
            WatermarkMode::None
        );

        let empty_text = ipc(&state, 114, "setWatermark", r#"{"text":""}"#);
        assert_eq!(
            empty_text.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
    }

    #[test]
    fn get_settings_reports_watermark_mode_and_custom_text_for_the_shell() {
        use crate::watermark::WatermarkMode;
        let (_dir, state) = test_service();

        // The shell must be able to read back what it stored: mode and custom text.
        let custom = ipc(
            &state,
            120,
            "setWatermark",
            r#"{"enabled":true,"mode":"custom_with_default","text":"Shell Mark"}"#,
        );
        assert!(custom.ok, "{:?}", custom.error);
        let settings = ipc(&state, 121, "getSettings", "null");
        let wm = &settings.result.as_ref().expect("getSettings result")["watermark"];
        assert_eq!(wm["mode"], json!("custom_with_default"));
        assert_eq!(wm["moving"]["content"]["text"], json!("Shell Mark"));

        // A mode-only change keeps the custom text; the shell sends no text in that case.
        let default = ipc(
            &state,
            122,
            "setWatermark",
            r#"{"enabled":true,"mode":"default"}"#,
        );
        assert!(default.ok, "{:?}", default.error);
        let settings = ipc(&state, 123, "getSettings", "null");
        let wm = &settings.result.as_ref().expect("getSettings result")["watermark"];
        assert_eq!(wm["mode"], json!("default"));
        assert_eq!(wm["moving"]["content"]["text"], json!("Shell Mark"));

        // A loaded custom-only configuration is reported as such (not hidden as default)
        // and its text survives an unrelated text edit that keeps the switches.
        state
            .lock()
            .unwrap()
            .config
            .watermark
            .set_mode(WatermarkMode::CustomOnly);
        let settings = ipc(&state, 124, "getSettings", "null");
        let wm = &settings.result.as_ref().expect("getSettings result")["watermark"];
        assert_eq!(wm["mode"], json!("custom_only"));
        let edit = ipc(
            &state,
            125,
            "setWatermark",
            r#"{"enabled":true,"text":"Edited"}"#,
        );
        assert!(edit.ok, "{:?}", edit.error);
        assert_eq!(
            state.lock().unwrap().config.watermark.mode(),
            WatermarkMode::CustomOnly
        );
        let settings = ipc(&state, 126, "getSettings", "null");
        let wm = &settings.result.as_ref().expect("getSettings result")["watermark"];
        assert_eq!(wm["mode"], json!("custom_only"));
        assert_eq!(wm["moving"]["content"]["text"], json!("Edited"));
    }

    #[test]
    fn replay_touch_ipc_resolves_tokens_only() {
        let (_dir, state) = test_service();
        let set = ipc(
            &state,
            110,
            "setReplayTouch",
            r#"{"enabled":false,"opacity":0.4}"#,
        );
        assert!(set.ok, "{:?}", set.error);
        assert_eq!(state.lock().unwrap().config.replay_touch.opacity, 0.4);

        // A raw path string is not a token and must be rejected.
        let raw = ipc(
            &state,
            111,
            "setReplayTouch",
            r#"{"replayPath":"C:/secret/replay.gz"}"#,
        );
        assert_eq!(raw.error.as_ref().map(|e| e.code), Some("invalid_argument"));
        // An unknown token is rejected as well.
        let unknown = ipc(
            &state,
            112,
            "setReplayTouch",
            r#"{"replayPath":{"kind":"path_token","token":"path-999"}}"#,
        );
        assert_eq!(
            unknown.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
        // Enabling without a replay file cannot succeed.
        let enable = ipc(&state, 113, "setReplayTouch", r#"{"enabled":true}"#);
        assert!(!enable.ok);
        assert!(state
            .lock()
            .unwrap()
            .config
            .replay_touch
            .replay_path
            .is_none());

        let replay_pick = ipc(&state, 114, "pickPath", r#"{"purpose":"bogus"}"#);
        assert_eq!(
            replay_pick.error.as_ref().map(|e| e.code),
            Some("invalid_argument")
        );
    }

    #[test]
    fn replay_overlay_style_controls_persist_and_reject_out_of_range() {
        let (_dir, state) = test_service();
        let set = ipc(
            &state,
            120,
            "setReplayTouch",
            r#"{"opacity":0.25,"radius":40.5,"thickness":6}"#,
        );
        assert!(set.ok, "{:?}", set.error);
        {
            let guard = state.lock().unwrap();
            assert_eq!(guard.config.replay_touch.opacity, 0.25);
            assert_eq!(guard.config.replay_touch.radius, 40.5);
            assert_eq!(guard.config.replay_touch.thickness, 6.0);
        }
        // Each out-of-range value is refused and leaves every stored value unchanged.
        for (id, params) in [
            (121, r#"{"opacity":1.5}"#),
            (122, r#"{"opacity":-0.1}"#),
            (123, r#"{"radius":0}"#),
            (124, r#"{"radius":2000}"#),
            (125, r#"{"thickness":0}"#),
            (126, r#"{"thickness":300}"#),
            (127, r#"{"radius":"big"}"#),
        ] {
            let rejected = ipc(&state, id, "setReplayTouch", params);
            assert!(!rejected.ok, "{params} was accepted");
            assert_eq!(
                rejected.error.as_ref().map(|e| e.code),
                Some("invalid_argument"),
                "{params}"
            );
        }
        let guard = state.lock().unwrap();
        assert_eq!(guard.config.replay_touch.opacity, 0.25);
        assert_eq!(guard.config.replay_touch.radius, 40.5);
        assert_eq!(guard.config.replay_touch.thickness, 6.0);
    }

    #[test]
    fn preview_audio_is_best_effort_and_reports_why_it_is_not_playing() {
        let (dir, state) = test_service();
        let init = ipc(
            &state,
            130,
            "previewInit",
            r#"{"width":320,"height":180,"initialTimeSeconds":1.0}"#,
        );
        assert!(init.ok, "{:?}", init.error);

        // Type errors are refused before any state changes.
        let bad = ipc(&state, 131, "setPreviewAudio", r#"{"enabled":"yes"}"#);
        assert_eq!(bad.error.as_ref().map(|e| e.code), Some("invalid_argument"));

        // Turned off: play still works, audio reports "off".
        let off = ipc(&state, 132, "setPreviewAudio", r#"{"enabled":false}"#);
        assert!(off.ok);
        let played = ipc(&state, 133, "previewPlay", "{}");
        assert!(played.ok, "{:?}", played.error);
        let result = played.result.clone().expect("result");
        assert_eq!(result["playing"], json!(true));
        assert_eq!(result["audio"]["state"], json!("off"));
        ipc(&state, 134, "previewPause", "{}");

        // Enabled, but the chart has no background music: reported, playback continues.
        ipc(&state, 135, "setPreviewAudio", r#"{"enabled":true}"#);
        let no_bgm = ipc(&state, 136, "previewPlay", "{}");
        let result = no_bgm.result.clone().expect("result");
        assert_eq!(result["playing"], json!(true));
        assert_eq!(result["audio"]["state"], json!("unavailable"));
        assert_eq!(
            result["audio"]["message"],
            json!("this chart has no background music file")
        );
        ipc(&state, 137, "previewPause", "{}");

        // A BGM path that does not exist is refused by the native check, not by the device.
        state.lock().unwrap().chart_bgm = Some(dir.path().join("missing-bgm.mp3"));
        let missing = ipc(&state, 138, "previewPlay", "{}");
        let result = missing.result.clone().expect("result");
        assert_eq!(result["audio"]["state"], json!("unavailable"));
        assert!(result["audio"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("background music file not found")));
        assert!(state.lock().unwrap().preview_audio.is_none());

        // Muted speed mode is its own reason.
        state.lock().unwrap().config.audio_speed_mode =
            crate::export_timeline::AudioSpeedMode::Mute;
        let muted = ipc(&state, 139, "previewPlay", "{}");
        assert_eq!(
            muted.result.as_ref().map(|r| r["audio"]["message"].clone()),
            Some(json!("audio speed mode is mute"))
        );
    }

    #[test]
    fn get_settings_never_exposes_path_fields() {
        let (_dir, state) = test_service();
        {
            let mut guard = state.lock().unwrap();
            guard.config.level = PathBuf::from("C:/secret/level.json");
            guard.config.music = Some(PathBuf::from("C:/secret/song.mp3"));
            guard.config.replay_touch.replay_path = Some(PathBuf::from("C:/secret/replay.gz"));
        }
        let settings = ipc(&state, 120, "getSettings", "null");
        assert!(settings.ok);
        let value = settings.result.expect("settings result");
        assert!(value["level"].is_null());
        assert!(value["music"].is_null());
        assert!(value["replayTouch"].is_null() || value["replay_touch"]["replay_path"].is_null());
        assert!(!value.to_string().contains("C:/secret"));
    }

    #[test]
    fn redact_paths_and_native_path_preservation_are_pure() {
        let mut value = json!({
            "level": "C:/a.json",
            "resource_overrides": { "particles": "C:/p" },
            "watermark": { "assets": { "logo": "C:/logo.png" }, "enabled": true },
            "presentation": { "metadata_overrides": { "cover_path": "C:/cover.png", "title": "Song" } },
            "list": [ { "output": "C:/out.mp4" } ],
        });
        redact_paths(&mut value);
        assert!(value["level"].is_null());
        assert!(value["resource_overrides"]["particles"].is_null());
        assert!(value["watermark"]["assets"].is_null());
        assert_eq!(value["watermark"]["enabled"], json!(true));
        assert!(value["presentation"]["metadata_overrides"]["cover_path"].is_null());
        assert_eq!(
            value["presentation"]["metadata_overrides"]["title"],
            json!("Song")
        );
        assert!(value["list"][0]["output"].is_null());

        let current = crate::render::RenderConfig {
            level: PathBuf::from("native/level.json"),
            output: Some(PathBuf::from("native/out.mp4")),
            ..Default::default()
        };
        let mut next = crate::render::RenderConfig {
            level: PathBuf::from("WebView/injected.json"),
            ..Default::default()
        };
        preserve_native_paths(&mut next, &current);
        assert_eq!(next.level, PathBuf::from("native/level.json"));
        assert_eq!(next.output, Some(PathBuf::from("native/out.mp4")));
    }
}
