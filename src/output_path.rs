//! Output-path guards shared by every export entry point (CLI, GUI queue and
//! job manager). Each entry point reaches [`reject_reserved_device_name`]
//! before any rendering starts.

use anyhow::{bail, Result};
use std::path::Path;

/// Windows DOS device names. A path component whose stem (the text before the
/// first dot, ignoring trailing spaces, case-insensitive) is one of these names
/// is a device, not a file or folder, so it must be refused.
const RESERVED_DEVICE_STEMS: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Returns the first path component that names a reserved device, if any.
pub(crate) fn reserved_device_component(path: &Path) -> Option<String> {
    path.components().find_map(|component| {
        let name = component.as_os_str().to_string_lossy();
        let stem = name
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end_matches(' ');
        RESERVED_DEVICE_STEMS
            .iter()
            .any(|reserved| stem.eq_ignore_ascii_case(reserved))
            .then(|| name.into_owned())
    })
}

/// Refuses an output path that routes through a Windows reserved device name
/// (for example `<dir>\CON\x.mp4`), which Windows would otherwise accept as a
/// directory. A no-op on other platforms.
pub fn reject_reserved_device_name(path: &Path) -> Result<()> {
    if !cfg!(windows) {
        return Ok(());
    }
    if let Some(component) = reserved_device_component(path) {
        bail!(
            "output path uses the reserved Windows device name {component}: {} (choose a file or folder name that is not a device name such as CON, PRN, AUX, NUL, COM1-9 or LPT1-9)",
            path.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    // Backslash-separated paths split into components only on Windows.
    #[cfg(windows)]
    #[test]
    fn matches_reserved_names_in_any_component_case_insensitively() {
        for path in [
            r"C:\out\CON\x.mp4",
            r"C:\out\con\x.mp4",
            r"C:\out\NUL.mp4",
            r"C:\out\prn.txt\x.mp4",
            r"C:\out\Aux\x.mp4",
            r"C:\out\COM1\x.mp4",
            r"C:\out\com9.mp4",
            r"C:\out\LPT1\x.mp4",
            r"C:\out\lpt9.dir\x.mp4",
            r"C:\out\CON .mp4",
            "CON.mp4",
        ] {
            assert!(
                reserved_device_component(&PathBuf::from(path)).is_some(),
                "{path} should be a reserved device path"
            );
        }
    }

    #[test]
    fn ignores_names_that_only_contain_reserved_words() {
        for path in [
            r"C:\out\CONSOLE\x.mp4",
            r"C:\out\CONTROL.mp4",
            r"C:\out\COM10\x.mp4",
            r"C:\out\LPT0\x.mp4",
            r"C:\out\my-NUL-clip.mp4",
            r"C:\out\video.mp4",
            r"C:\out\nested\dir\x.mp4",
        ] {
            assert!(
                reserved_device_component(&PathBuf::from(path)).is_none(),
                "{path} should not be a reserved device path"
            );
        }
    }

    #[test]
    fn export_preflight_refuses_reserved_output_before_rendering() {
        let dir = std::env::temp_dir().join(format!(
            "sono-output-path-test-{}-{}",
            std::process::id(),
            crate::performance::unix_time_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(dir.clone());
        let file = |name: &str| {
            let path = dir.join(name);
            std::fs::write(&path, b"x").unwrap();
            path
        };
        let mut config = crate::render::RenderConfig::default();
        config.engine = file("engine.zip");
        config.resources = file("skin.scp");
        config.level = file("level.json");
        config.layers.bgm = false;
        config.output = Some(dir.join("CON").join("x.mp4"));
        let result = config.validate_export_inputs();
        if cfg!(windows) {
            let error = result.expect_err("CON output directory must be refused");
            assert!(format!("{error:#}").contains("reserved Windows device name CON"));
            assert!(
                !dir.join("CON").exists(),
                "refusal must not create the device directory"
            );
        } else {
            assert!(result.is_ok());
        }
    }

    #[test]
    fn reserved_path_is_rejected_only_on_windows() {
        let path = PathBuf::from(r"C:\out\CON\x.mp4");
        let result = reject_reserved_device_name(&path);
        if cfg!(windows) {
            let error = result.expect_err("reserved device component must be rejected");
            let message = format!("{error:#}");
            assert!(
                message.contains("reserved Windows device name CON"),
                "{message}"
            );
        } else {
            assert!(result.is_ok());
        }
        assert!(reject_reserved_device_name(Path::new(r"C:\out\video.mp4")).is_ok());
    }
}
