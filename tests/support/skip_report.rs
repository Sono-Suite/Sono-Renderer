//! Visible skip reporting for integration tests.
//!
//! A test whose local fixture or host capability is missing must not pass
//! silently. `report_skip` prints a `SKIPPED` line (visible with
//! `--nocapture`) and appends a record to `<target>/test-skips.log`, which the
//! CI workflow prints after the test step. The test still returns, so the run
//! stays green when the fixture is absent; the record makes the gap visible.

#![allow(dead_code)]

use std::io::Write;
use std::path::PathBuf;

fn skip_log_path() -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => PathBuf::from(dir).join("test-skips.log"),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-skips.log"),
    }
}

pub fn report_skip(test: &str, reason: &str) {
    eprintln!("SKIPPED {test}: {reason}");
    let path = skip_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(file, "SKIPPED {test}: {reason}");
    }
}
