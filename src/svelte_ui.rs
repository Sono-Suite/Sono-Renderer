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
        let recoverable = matches!(code, "invalid_argument" | "io_error");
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
        "getDiagnostics" => IpcResponse::success(
            req.id,
            json!({
                "platform": "desktop",
                "protocolVersion": PROTOCOL_VERSION,
                "activeJobs": 0,
                "rendererVersion": env!("CARGO_PKG_VERSION"),
            }),
        ),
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
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let ipc_proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Sono-Renderer (Experimental Svelte UI)")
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
        .with_url(&format!("{TRUSTED_ORIGIN}/"))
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

    fn test_service() -> (tempfile::TempDir, Arc<Mutex<AppService>>) {
        let dir = tempfile::tempdir().expect("tempdir");
        let prefs_path = dir.path().join("workspace-preferences.json");
        let service = AppService::open(prefs_path).expect("open AppService");
        (dir, Arc::new(Mutex::new(service)))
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
        std::fs::write(&index, b"<!doctype html>").unwrap();

        assert_eq!(
            resolve_bundled_asset_path(dir.path(), "/"),
            Some(index.clone())
        );
        assert_eq!(resolve_bundled_asset_path(dir.path(), "/?v=1"), Some(index));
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
}
