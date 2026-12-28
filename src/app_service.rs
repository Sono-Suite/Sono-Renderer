//! Shared desktop application service coordinating resource resolution,
//! workspace preferences, export validation, and controlled video export.
//!
//! Desktop-only facade (`src/lib.rs`); intentionally excluded from
//! `web/crates/renderer-core`.

use crate::{
    chart_acquisition::{
        download_chart_bundle, fetch_level_info, level_info_url, parse_chart_reference,
        to_metadata_overrides, AcquiredChartPaths, ChartSource,
    },
    chart_presentation::ChartMetadataOverrides,
    export_control::ExportControl,
    export_progress::ProgressSink,
    render::RenderConfig,
    resource_resolver::{resolve_local_chart_resources, ResolvedChartResources, ResourceCache},
    video_export::{export_config_controlled, ExportReport},
    workspace::{default_path, WorkspacePreferences},
};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Result returned by [`AppService::acquire_chart`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartAcquisitionOutcome {
    pub chart_id: String,
    pub source: ChartSource,
    pub level_info_url: String,
    pub fetched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paths: Option<AcquiredChartPaths>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_overrides: Option<ChartMetadataOverrides>,
    /// Notes for the user about the download (for example a preview clip used in
    /// place of the full music). Empty when nothing needs attention.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Serializable desktop preview state snapshot matching `api-contract.ts::PreviewState`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStateSnapshot {
    pub initialized: bool,
    pub playing: bool,
    pub stage: String,
    pub current_time_seconds: f64,
    pub width: u32,
    pub height: u32,
}

impl Default for PreviewStateSnapshot {
    fn default() -> Self {
        Self {
            initialized: false,
            playing: false,
            stage: "gameplay".to_owned(),
            current_time_seconds: 0.0,
            width: 1280,
            height: 720,
        }
    }
}

fn validate_preview_dims(width: u32, height: u32) -> Result<()> {
    if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) {
        bail!("preview dimensions must be in 1..=8192");
    }
    Ok(())
}

fn validate_preview_stage(stage: &str) -> Result<()> {
    if !matches!(stage, "intro" | "gameplay" | "results") {
        bail!("preview stage must be 'intro', 'gameplay', or 'results'");
    }
    Ok(())
}

/// Reusable desktop service aggregating local chart resolution, preferences
/// persistence, validation, and controlled export dispatch.
#[derive(Debug)]
pub struct AppService {
    pub resources: ResourceCache,
    pub preferences_path: PathBuf,
    pub preferences: WorkspacePreferences,
    pub active_render_config: RenderConfig,
    pub preview_state: PreviewStateSnapshot,
}

impl AppService {
    /// Open the service at an explicit workspace preferences path.
    pub fn open(preferences_path: PathBuf) -> Result<Self> {
        let preferences = WorkspacePreferences::load(&preferences_path)?;
        Ok(Self {
            resources: ResourceCache::new(),
            preferences_path,
            preferences,
            active_render_config: RenderConfig::default(),
            preview_state: PreviewStateSnapshot::default(),
        })
    }

    /// Reset active render configuration to defaults.
    pub fn reset_render_config(&mut self) {
        self.active_render_config = RenderConfig::default();
    }

    pub fn preview_init(
        &mut self,
        width: u32,
        height: u32,
        stage: Option<&str>,
        initial_time_seconds: Option<f64>,
    ) -> Result<&PreviewStateSnapshot> {
        validate_preview_dims(width, height)?;
        let stage = stage.unwrap_or("gameplay");
        validate_preview_stage(stage)?;
        let t = initial_time_seconds.unwrap_or(0.0);
        if !t.is_finite() || t < 0.0 {
            bail!("initialTimeSeconds must be finite and >= 0");
        }
        self.preview_state = PreviewStateSnapshot {
            initialized: true,
            playing: false,
            stage: stage.to_owned(),
            current_time_seconds: t,
            width,
            height,
        };
        Ok(&self.preview_state)
    }

    pub fn preview_set_playing(&mut self, playing: bool) -> &PreviewStateSnapshot {
        self.preview_state.playing = playing && self.preview_state.initialized;
        &self.preview_state
    }

    pub fn preview_seek(&mut self, time_seconds: f64) -> Result<&PreviewStateSnapshot> {
        if !time_seconds.is_finite() || time_seconds < 0.0 {
            bail!("timeSeconds must be finite and >= 0");
        }
        self.preview_state.current_time_seconds = time_seconds;
        Ok(&self.preview_state)
    }

    pub fn preview_resize(&mut self, width: u32, height: u32) -> Result<&PreviewStateSnapshot> {
        validate_preview_dims(width, height)?;
        self.preview_state.width = width;
        self.preview_state.height = height;
        Ok(&self.preview_state)
    }

    pub fn preview_set_stage(&mut self, stage: &str) -> Result<&PreviewStateSnapshot> {
        validate_preview_stage(stage)?;
        self.preview_state.stage = stage.to_owned();
        Ok(&self.preview_state)
    }

    pub fn preview_dispose(&mut self) -> &PreviewStateSnapshot {
        self.preview_state.initialized = false;
        self.preview_state.playing = false;
        self.preview_state.current_time_seconds = 0.0;
        &self.preview_state
    }

    /// Open the service using the default platform workspace preferences path.
    pub fn open_default() -> Result<Self> {
        Self::open(default_path())
    }

    /// Reload workspace preferences from `self.preferences_path`.
    pub fn load_preferences(&mut self) -> Result<()> {
        self.preferences = WorkspacePreferences::load(&self.preferences_path)?;
        Ok(())
    }

    /// Persist `self.preferences` to `self.preferences_path`.
    pub fn save_preferences(&self) -> Result<()> {
        self.preferences.save(&self.preferences_path)
    }

    /// Resolve chart resources (engine, music, cover, metadata) using the
    /// shared resource cache.
    pub fn resolve_chart(&mut self, config: &RenderConfig) -> Result<ResolvedChartResources> {
        let engine_override =
            (!config.engine.as_os_str().is_empty()).then_some(config.engine.as_path());
        resolve_local_chart_resources(
            &mut self.resources,
            &config.level,
            engine_override,
            config.music.as_deref(),
            config.presentation.metadata_overrides.cover_path.as_deref(),
            &config.presentation.metadata_overrides,
        )
    }

    /// Validate render configuration and optional presentation settings before
    /// launching an export.
    pub fn validate_export(&self, config: &RenderConfig) -> Result<()> {
        config.validate()?;
        config.presentation.validate()?;
        Ok(())
    }

    /// Resolve a chart source URL and optionally fetch/download its bundle
    /// into `dest_dir` when `fetch == true`.
    pub fn acquire_chart(
        &self,
        chart_id: &str,
        instance_override: Option<&str>,
        dest_dir: &Path,
        fetch: bool,
    ) -> Result<ChartAcquisitionOutcome> {
        acquire_chart_outcome(chart_id, instance_override, dest_dir, fetch)
    }

    /// Execute a controlled video export with progress reporting and
    /// cancellation support.
    pub fn export(
        &self,
        config: &RenderConfig,
        control: ExportControl,
        sink: ProgressSink,
    ) -> Result<ExportReport> {
        self.validate_export(config)?;
        export_config_controlled(config, sink, control)
    }
}

/// Resolve a chart source and, when `fetch` is set, download its bundle into
/// `dest_dir`. Stateless: it never touches `AppService`, so IPC can run it off the
/// shared state lock. Uses a fresh, never-cancelled control; see
/// [`acquire_chart_outcome_controlled`] for cancel and progress.
pub fn acquire_chart_outcome(
    chart_id: &str,
    instance_override: Option<&str>,
    dest_dir: &Path,
    fetch: bool,
) -> Result<ChartAcquisitionOutcome> {
    acquire_chart_outcome_controlled(
        chart_id,
        instance_override,
        dest_dir,
        fetch,
        &ExportControl::default(),
    )
}

/// [`acquire_chart_outcome`] under `control`: cancelling it kills the active
/// `curl` child and returns a `Cancelled` error; progress lines go to `control.log`.
/// A download first clears the previous bundle files in `dest_dir`.
pub fn acquire_chart_outcome_controlled(
    chart_id: &str,
    instance_override: Option<&str>,
    dest_dir: &Path,
    fetch: bool,
    control: &ExportControl,
) -> Result<ChartAcquisitionOutcome> {
    let trimmed = chart_id.trim();
    if trimmed.is_empty() {
        bail!("chartId must be a non-empty string");
    }
    let Some((source, level_name)) = parse_chart_reference(trimmed, instance_override) else {
        bail!("unrecognized chart source prefix or URL for '{trimmed}'");
    };
    let info_url = level_info_url(&source, &level_name);
    if !fetch {
        return Ok(ChartAcquisitionOutcome {
            chart_id: level_name,
            source,
            level_info_url: info_url,
            fetched: false,
            paths: None,
            metadata_overrides: None,
            warnings: Vec::new(),
        });
    }
    control.check()?;
    control.log(format!("Fetching level info for {level_name}…"));
    let info = fetch_level_info(&source, &level_name, 60, control)?;
    control.check()?;
    let paths = download_chart_bundle(&source, &info, dest_dir, 120, control)?;
    let mut metadata_overrides = to_metadata_overrides(&info);
    metadata_overrides.cover_path = paths.cover_path.clone();
    let warnings = paths.warnings.clone();
    Ok(ChartAcquisitionOutcome {
        chart_id: level_name,
        source,
        level_info_url: info_url,
        fetched: true,
        paths: Some(paths),
        metadata_overrides: Some(metadata_overrides),
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_round_trip_on_tempfile() {
        let dir = tempfile::tempdir().expect("tempdir");
        let prefs_path = dir.path().join("workspace-preferences.json");

        let mut service = AppService::open(prefs_path.clone()).expect("open fresh preferences");
        service.save_preferences().expect("save preferences");
        assert!(prefs_path.is_file());

        service.load_preferences().expect("reload preferences");
        assert_eq!(service.preferences_path, prefs_path);
    }

    #[test]
    fn open_default_smoke_check() {
        let service = AppService::open_default().expect("open default AppService");
        assert!(!service.preferences_path.as_os_str().is_empty());
    }

    #[test]
    fn preview_state_lifecycle_and_validation() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut service =
            AppService::open(dir.path().join("workspace-preferences.json")).expect("open");
        assert!(!service.preview_state.initialized);
        assert!(service.preview_init(0, 720, None, None).is_err());
        assert!(service.preview_init(1280, 720, Some("bad"), None).is_err());
        assert!(service.preview_init(1280, 720, None, Some(-1.0)).is_err());

        let s = service
            .preview_init(1920, 1080, Some("intro"), Some(1.5))
            .expect("init");
        assert!(s.initialized);
        assert!(!s.playing);
        assert_eq!(s.stage, "intro");
        assert_eq!(s.current_time_seconds, 1.5);

        assert!(service.preview_set_playing(true).playing);
        assert!(!service.preview_set_playing(false).playing);
        assert_eq!(
            service
                .preview_seek(4.25)
                .expect("seek")
                .current_time_seconds,
            4.25
        );
        assert!(service.preview_seek(f64::NAN).is_err());
        assert_eq!(
            service.preview_resize(1280, 720).expect("resize").width,
            1280
        );
        assert_eq!(
            service.preview_set_stage("results").expect("stage").stage,
            "results"
        );
        assert!(!service.preview_dispose().initialized);
    }

    #[test]
    fn acquire_chart_url_resolution_mode_and_validation() {
        let dir = tempfile::tempdir().expect("tempdir");
        let service =
            AppService::open(dir.path().join("workspace-preferences.json")).expect("open");
        assert!(service
            .acquire_chart("   ", None, dir.path(), false)
            .is_err());
        assert!(service
            .acquire_chart("unknown-123", None, dir.path(), false)
            .is_err());

        let outcome = service
            .acquire_chart("sekai-best-123", None, dir.path(), false)
            .expect("resolve");
        assert_eq!(outcome.source.id, "sekai_best");
        assert!(!outcome.fetched);
        assert!(outcome.paths.is_none());
        assert!(outcome.level_info_url.contains("sekai-best-123"));
        assert!(outcome.warnings.is_empty());
    }

    #[test]
    fn cancelled_acquisition_stops_before_any_network_work() {
        let dir = tempfile::tempdir().expect("tempdir");
        let control = ExportControl::default();
        control.cancel();
        let err =
            acquire_chart_outcome_controlled("sekai-best-123", None, dir.path(), true, &control)
                .expect_err("a cancelled acquisition must not fetch");
        assert!(err.is::<crate::export_control::Cancelled>());
        assert!(!dir.path().join("level.data").exists());
    }
}
