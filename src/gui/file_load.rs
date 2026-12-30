//! Background file loading for the desktop shell.
//!
//! A file is read and parsed on a worker thread; the finished value is applied on the UI thread.
//! Starting a new load supersedes the previous one: its worker keeps running but its result is
//! discarded, because the receiver it would send to has been dropped and the generation no longer
//! matches. Nothing is applied from a load that has not finished.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread::JoinHandle;

/// Largest presentation (UI) profile accepted from disk, in bytes. Profiles are JSON plus separate
/// asset files; anything beyond this is rejected before it is read.
pub(crate) const MAX_UI_PROFILE_BYTES: u64 = 16 * 1024 * 1024;

/// Rejects a profile file that is larger than [`MAX_UI_PROFILE_BYTES`].
pub(crate) fn check_ui_profile_size(path: &Path, len: u64) -> Result<(), String> {
    if len > MAX_UI_PROFILE_BYTES {
        return Err(format!(
            "Gameplay UI profile {} is {len} bytes; the limit is {MAX_UI_PROFILE_BYTES} bytes.",
            path.display()
        ));
    }
    Ok(())
}

/// Reads a UI profile and its assets off the UI thread, with the same resolution the synchronous
/// path used (`set_ui_profile` then `load_external_data`).
pub(crate) fn load_ui_profile(path: PathBuf) -> Result<crate::render_ui::RendererUiConfig, String> {
    let len = std::fs::metadata(&path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?
        .len();
    check_ui_profile_size(&path, len)?;
    let mut ui = crate::render_ui::RendererUiConfig::load_profile(&path)
        .map_err(|error| format!("{error:#}"))?;
    ui.resolve_profile_resources(&path);
    ui.load_external_data()
        .map_err(|error| format!("{error:#}"))?;
    Ok(ui)
}

/// Tracks at most one pending background load. `I` says what the UI does with the result, `T` is the result.
pub(crate) struct FileLoads<I, T> {
    next_generation: u64,
    current: Option<PendingLoad<I, T>>,
}

struct PendingLoad<I, T> {
    generation: u64,
    label: String,
    intent: I,
    result: Receiver<(u64, Result<T, String>)>,
    _worker: JoinHandle<()>,
}

impl<I, T> Default for FileLoads<I, T> {
    fn default() -> Self {
        Self {
            next_generation: 0,
            current: None,
        }
    }
}

impl<I, T: Send + 'static> FileLoads<I, T> {
    /// Starts `work` on a worker thread. Any earlier pending load is superseded and its result will be ignored.
    pub(crate) fn start(
        &mut self,
        label: impl Into<String>,
        intent: I,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> u64 {
        self.next_generation += 1;
        let generation = self.next_generation;
        let (tx, result) = mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || {
            // The send fails when this load was superseded; that is the intended way to drop it.
            let _ = tx.send((generation, work()));
        });
        self.current = Some(PendingLoad {
            generation,
            label: label.into(),
            intent,
            result,
            _worker: worker,
        });
        generation
    }

    /// True while a load is running. Callers must not start an export, preview or new load from half-loaded state.
    pub(crate) fn is_pending(&self) -> bool {
        self.current.is_some()
    }

    /// The message for the spinner, e.g. "Loading level".
    pub(crate) fn label(&self) -> Option<&str> {
        self.current.as_ref().map(|load| load.label.as_str())
    }

    /// Returns the finished result of the current load, or `None` while it still runs.
    pub(crate) fn poll(&mut self) -> Option<(I, Result<T, String>)> {
        let pending = self.current.as_ref()?;
        match pending.result.try_recv() {
            Ok((generation, result)) => {
                if generation != pending.generation {
                    return None;
                }
                let finished = self.current.take()?;
                Some((finished.intent, result))
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                let finished = self.current.take()?;
                Some((
                    finished.intent,
                    Err("The file loader stopped before it finished.".to_owned()),
                ))
            }
        }
    }
}

/// What the desktop shell does with a finished background load.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FileLoadIntent {
    OpenProject,
    /// A single dropped file that may be a project; anything else is routed as a normal drop.
    DropProbe(Vec<PathBuf>),
    ChartLevel,
    UiProfile,
    /// A moved project whose missing inputs are being relocated; `missing` lists them as they were shown.
    LocateProject {
        missing: Vec<(String, PathBuf)>,
    },
    /// A PNG chosen for the moving watermark image.
    WatermarkImage,
}

/// A finished background read, ready to be applied on the UI thread.
pub(crate) enum LoadedFile {
    Project {
        path: PathBuf,
        project: crate::project::RenderProject,
    },
    ChartLevel {
        document: crate::chart_studio::ChartDocument,
    },
    UiProfile {
        path: PathBuf,
        ui: crate::render_ui::RendererUiConfig,
    },
    /// The profile could not be loaded completely, but its layout can be repaired in place.
    UiProfileRepair {
        path: PathBuf,
        ui: crate::render_ui::RendererUiConfig,
        message: String,
    },
    /// The file is a presentation asset pack, not a gameplay UI profile; the user is asked first.
    AssetPack { path: PathBuf },
    /// A decoded moving-watermark image, with the stored copy that a saved project reloads.
    WatermarkImage {
        source: PathBuf,
        stored: PathBuf,
        bitmap: crate::render_ui::UiBitmap,
    },
}

/// Reads and parses a render project. Errors carry the same text the synchronous path showed.
pub(crate) fn load_render_project(path: &Path) -> Result<LoadedFile, String> {
    crate::project::RenderProject::load(path)
        .map(|project| LoadedFile::Project {
            path: path.to_path_buf(),
            project,
        })
        .map_err(|error| format!("{error:#}"))
}

/// Reads a LevelData file; the document is built here so the UI thread only installs it.
pub(crate) fn load_chart_level(path: PathBuf) -> Result<LoadedFile, String> {
    let mut level =
        crate::formats::load_level_bounded(&path, crate::chart_studio::MAX_LEVELDATA_BYTES)
            .map_err(|error| format!("Could not open LevelData: {error:#}"))?;
    // Legacy package adapters attach item.json to this compatibility field; item metadata is not
    // part of standalone LevelData.
    if path.is_dir()
        || path
            .extension()
            .is_some_and(|extension| extension.to_string_lossy().eq_ignore_ascii_case("zip"))
    {
        level.metadata = None;
    }
    let mut document = crate::chart_studio::ChartDocument::new(level);
    document.mark_saved(Some(path));
    Ok(LoadedFile::ChartLevel { document })
}

/// Reads a presentation file for "Load UI Profile": size-checked, asset packs detected, and a
/// profile with missing assets offered for repair. Asset resolution matches `set_ui_profile`.
pub(crate) fn read_ui_profile_selection(path: PathBuf) -> Result<LoadedFile, String> {
    let len = std::fs::metadata(&path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?
        .len();
    check_ui_profile_size(&path, len)?;
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    let is_pack = serde_json::from_slice::<serde_json::Value>(&bytes)
        .ok()
        .and_then(|json| {
            json.get("format")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .is_some_and(|format| format == crate::presentation_assets::ASSET_PACK_FORMAT);
    if is_pack {
        return Ok(LoadedFile::AssetPack { path });
    }
    match load_ui_profile(path.clone()) {
        Ok(ui) => Ok(LoadedFile::UiProfile { path, ui }),
        Err(message) => {
            let repairable = crate::render_ui::RendererUiConfig::load_profile_for_repair(&path)
                .ok()
                .filter(|ui| ui.asset_pack.is_some());
            match repairable {
                Some(ui) => Ok(LoadedFile::UiProfileRepair { path, ui, message }),
                None => Err(format!("Gameplay UI profile failed: {message}")),
            }
        }
    }
}

/// Reads a PNG chosen for the moving watermark, on the worker thread. The file must be a PNG of at
/// most `MAX_WATERMARK_ASSET_BYTES`, and its decoded side must be at most
/// `MAX_WATERMARK_ASSET_DIMENSION`; the same rules as profile assets. The accepted bytes are
/// copied into `store_dir` under their SHA-1 name, so a saved project keeps its image.
pub(crate) fn read_watermark_image(path: &Path, store_dir: &Path) -> Result<LoadedFile, String> {
    let is_png = path
        .extension()
        .is_some_and(|extension| extension.to_string_lossy().eq_ignore_ascii_case("png"));
    if !is_png {
        return Err(format!(
            "Watermark image {} is not a PNG file. Choose a .png image.",
            path.display()
        ));
    }
    let limit = crate::watermark::MAX_WATERMARK_ASSET_BYTES;
    let len = std::fs::metadata(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?
        .len();
    if len > limit as u64 {
        return Err(format!(
            "Watermark image {} is {len} bytes; the limit is {limit} bytes (8 MiB).",
            path.display()
        ));
    }
    let bytes = std::fs::read(path)
        .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    if bytes.len() > limit {
        return Err(format!(
            "Watermark image {} is {} bytes; the limit is {limit} bytes (8 MiB).",
            path.display(),
            bytes.len()
        ));
    }
    let bitmap = crate::watermark::decode_watermark_asset(
        crate::watermark::GUI_MOVING_IMAGE_ASSET,
        &bytes,
    )
    .map_err(|error| {
        format!(
            "Watermark image {} was rejected: {error:#}. Images must be PNG files of at most {} px per side.",
            path.display(),
            crate::watermark::MAX_WATERMARK_ASSET_DIMENSION
        )
    })?;
    let stored = store_watermark_image(store_dir, &bytes)?;
    Ok(LoadedFile::WatermarkImage {
        source: path.to_path_buf(),
        stored,
        bitmap,
    })
}

/// Writes the accepted PNG bytes into `store_dir` under their SHA-1 name and returns that path.
/// An identical file that is already stored is reused.
fn store_watermark_image(store_dir: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    use sha1::{Digest, Sha1};
    let digest: String = Sha1::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let target = store_dir.join(format!("{digest}.png"));
    if std::fs::read(&target).is_ok_and(|existing| existing == bytes) {
        return Ok(target);
    }
    std::fs::create_dir_all(store_dir)
        .map_err(|error| format!("Could not create {}: {error}", store_dir.display()))?;
    let temporary = store_dir.join(format!("{digest}.png.tmp"));
    std::fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not store the watermark image: {error}"))?;
    std::fs::rename(&temporary, &target).map_err(|error| {
        let _ = std::fs::remove_file(&temporary);
        format!("Could not store the watermark image: {error}")
    })?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait<I, T: Send + 'static>(loads: &mut FileLoads<I, T>) -> (I, Result<T, String>) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(done) = loads.poll() {
                return done;
            }
            assert!(Instant::now() < deadline, "background load did not finish");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_successful_load_is_applied_once_with_its_intent() {
        let mut loads: FileLoads<&str, u32> = FileLoads::default();
        loads.start("Loading level", "chart", || Ok(7));
        assert!(loads.is_pending());
        assert_eq!(loads.label(), Some("Loading level"));
        let (intent, result) = wait(&mut loads);
        assert_eq!(intent, "chart");
        assert_eq!(result, Ok(7));
        assert!(!loads.is_pending());
        assert!(
            loads.poll().is_none(),
            "a finished load is not delivered twice"
        );
    }

    #[test]
    fn an_error_is_delivered_with_its_message_and_clears_the_spinner() {
        let mut loads: FileLoads<u8, u32> = FileLoads::default();
        loads.start("Loading project", 1, || {
            Err("Could not open project: bad json".into())
        });
        let (intent, result) = wait(&mut loads);
        assert_eq!(intent, 1);
        assert_eq!(result, Err("Could not open project: bad json".to_owned()));
        assert!(!loads.is_pending());
    }

    #[test]
    fn a_superseded_load_never_overwrites_the_newer_result() {
        let mut loads: FileLoads<&str, &str> = FileLoads::default();
        let (release, gate) = mpsc::channel::<()>();
        loads.start("Loading old file", "old", move || {
            let _ = gate.recv();
            Ok("old result")
        });
        // The user chooses another file while the first one is still being read.
        loads.start("Loading new file", "new", || Ok("new result"));
        let (intent, result) = wait(&mut loads);
        assert_eq!(intent, "new");
        assert_eq!(result, Ok("new result"));
        // The old worker finishes now; its result must not be delivered.
        release.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert!(loads.poll().is_none());
        assert!(!loads.is_pending());
    }

    #[test]
    fn oversized_ui_profiles_are_rejected_before_reading() {
        let path = Path::new("profile.json");
        assert!(check_ui_profile_size(path, MAX_UI_PROFILE_BYTES).is_ok());
        let error = check_ui_profile_size(path, MAX_UI_PROFILE_BYTES + 1).unwrap_err();
        assert!(error.contains("limit"), "{error}");
    }
}

#[cfg(test)]
mod watermark_image_tests {
    use super::*;

    /// A per-test directory under `TestingSuite/tmp-v134-desktop`, removed when the test ends.
    fn scratch() -> tempfile::TempDir {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("TestingSuite")
            .join("tmp-v134-desktop");
        std::fs::create_dir_all(&base).unwrap();
        tempfile::Builder::new()
            .prefix("watermark-image-")
            .tempdir_in(base)
            .unwrap()
    }

    fn write_png(path: &Path, width: u32, height: u32) {
        let image = image::RgbaImage::from_pixel(width, height, image::Rgba([200, 30, 30, 255]));
        image.save(path).unwrap();
    }

    #[test]
    fn a_valid_png_is_decoded_and_its_copy_is_stored() {
        let dir = scratch();
        let source = dir.path().join("mark.png");
        write_png(&source, 8, 4);
        let store = dir.path().join("store");
        let Ok(LoadedFile::WatermarkImage {
            source: got_source,
            stored,
            bitmap,
        }) = read_watermark_image(&source, &store)
        else {
            panic!("a valid PNG must load");
        };
        assert_eq!(got_source, source);
        assert_eq!((bitmap.width, bitmap.height), (8, 4));
        assert_eq!(stored.parent(), Some(store.as_path()));
        assert_eq!(
            std::fs::read(&stored).unwrap(),
            std::fs::read(&source).unwrap()
        );
        // The same bytes reuse the stored copy instead of writing a second one.
        let Ok(LoadedFile::WatermarkImage { stored: again, .. }) =
            read_watermark_image(&source, &store)
        else {
            panic!("the same PNG must load again");
        };
        assert_eq!(again, stored);
    }

    #[test]
    fn a_non_png_file_is_rejected_by_extension() {
        let dir = scratch();
        let source = dir.path().join("mark.jpg");
        std::fs::write(&source, b"not used").unwrap();
        let Err(message) = read_watermark_image(&source, &dir.path().join("store")) else {
            panic!("a JPEG name must be rejected");
        };
        assert!(message.contains("not a PNG file"), "{message}");
    }

    #[test]
    fn an_oversize_file_is_rejected_before_it_is_decoded() {
        let dir = scratch();
        let source = dir.path().join("big.png");
        let limit = crate::watermark::MAX_WATERMARK_ASSET_BYTES;
        std::fs::write(&source, vec![0_u8; limit + 1]).unwrap();
        let Err(message) = read_watermark_image(&source, &dir.path().join("store")) else {
            panic!("an oversize PNG must be rejected");
        };
        assert!(message.contains("limit"), "{message}");
        assert!(message.contains("8 MiB"), "{message}");
    }

    #[test]
    fn an_invalid_png_is_rejected_with_the_file_name() {
        let dir = scratch();
        let source = dir.path().join("broken.png");
        std::fs::write(&source, b"definitely not a png").unwrap();
        let store = dir.path().join("store");
        let Err(message) = read_watermark_image(&source, &store) else {
            panic!("garbage bytes must be rejected");
        };
        assert!(message.contains("was rejected"), "{message}");
        assert!(message.contains("broken.png"), "{message}");
        assert!(!store.exists(), "a rejected file must not be stored");
    }

    #[test]
    fn an_image_over_the_dimension_limit_is_rejected() {
        let dir = scratch();
        let source = dir.path().join("wide.png");
        write_png(
            &source,
            crate::watermark::MAX_WATERMARK_ASSET_DIMENSION + 1,
            1,
        );
        let Err(message) = read_watermark_image(&source, &dir.path().join("store")) else {
            panic!("a 4097 px image must be rejected");
        };
        assert!(message.contains("4096"), "{message}");
    }
}
