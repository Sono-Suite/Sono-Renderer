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
