//! A stdout reader that closes early must not make the CLI panic.

use std::path::PathBuf;
use std::process::{Command, Stdio};

struct IsolatedAppData(PathBuf);

impl IsolatedAppData {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "sono-renderer-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for IsolatedAppData {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn closed_stdout_reader_does_not_panic_the_cli() {
    let appdata = IsolatedAppData::new("stdout-pipe");
    let mut child = Command::new(env!("CARGO_BIN_EXE_renderer"))
        .arg("capabilities")
        .env("APPDATA", &appdata.0)
        .env("LOCALAPPDATA", &appdata.0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn renderer");
    // Close the reader before the child writes its report, like `| head -0`.
    drop(child.stdout.take());
    let output = child.wait_with_output().expect("wait for renderer");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("panicked") && !stderr.contains("failed printing to stdout"),
        "closed stdout must not panic; stderr was: {stderr}"
    );
    assert!(
        output.status.success(),
        "closed stdout should end output quietly with a normal status; stderr was: {stderr}"
    );
}

#[test]
fn full_stdout_still_receives_the_report() {
    let appdata = IsolatedAppData::new("stdout-full");
    let output = Command::new(env!("CARGO_BIN_EXE_renderer"))
        .arg("capabilities")
        .env("APPDATA", &appdata.0)
        .env("LOCALAPPDATA", &appdata.0)
        .stdin(Stdio::null())
        .output()
        .expect("run renderer");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Backends: cpu, wgpu"),
        "stdout was: {stdout}"
    );
    assert!(stdout.contains("Export: Sono-Renderer render-config"));
}
