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
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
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
}

impl IpcResponse {
    fn success(id: u64, result: Value) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            id,
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    fn err(id: u64, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            id,
            ok: false,
            result: None,
            error: Some(IpcError {
                code,
                message: message.into(),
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
pub fn resolve_bundled_asset_path(root: &Path, request_path: &str) -> Option<PathBuf> {
    let trimmed = request_path
        .split('?')
        .next()
        .unwrap_or("/")
        .trim_start_matches('/');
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
        Some(full)
    } else {
        None
    }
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

fn locate_web_build_dir() -> Result<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bundled = dir.join("web-build");
            if bundled.join("index.html").is_file() {
                return Ok(bundled);
            }
        }
    }
    let dev_build = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web/build");
    if dev_build.join("index.html").is_file() {
        return Ok(dev_build);
    }
    bail!(
        "bundled Svelte frontend assets not found (expected `web-build/index.html` beside executable or `web/build/index.html`)"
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

/// Dispatch one validated IPC request against the shared `AppService`.
pub fn dispatch_ipc(service: &Arc<Mutex<AppService>>, raw: &str) -> IpcResponse {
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
    let mut guard = match service.lock() {
        Ok(g) => g,
        Err(_) => return IpcResponse::err(req.id, "internal_error", "AppService lock poisoned"),
    };
    match req.method.as_str() {
        "getCapabilities" => IpcResponse::success(req.id, desktop_capabilities_json()),
        "getPreferences" => match serde_json::to_value(&guard.preferences) {
            Ok(v) => IpcResponse::success(req.id, v),
            Err(err) => IpcResponse::err(req.id, "internal_error", err.to_string()),
        },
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
            guard.preferences.experimental_svelte_ui = enable_svelte;
            if let Err(err) = guard.save_preferences() {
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

/// Launch the experimental Svelte desktop shell using `tao` + `wry`.
///
/// Any initialization failure returns an `Err` so `launch_preferred_ui()` can
/// fall back automatically to the stable `egui` interface.
pub fn launch() -> Result<()> {
    let web_root = locate_web_build_dir()?;
    let service = Arc::new(Mutex::new(
        AppService::open_default().context("initializing shared AppService for Svelte UI")?,
    ));
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Sono-Renderer (Experimental Svelte UI)")
        .build(&event_loop)
        .context("creating Tao window for experimental Svelte UI")?;

    let protocol_root = web_root.clone();
    let ipc_service = Arc::clone(&service);
    let _webview = WebViewBuilder::new()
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
            let _response = dispatch_ipc(&ipc_service, request.body());
        })
        .with_url(&format!("{TRUSTED_ORIGIN}/"))
        .build(&window)
        .context("initializing Wry WebView for experimental Svelte UI")?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}
