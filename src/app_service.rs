//! Shared desktop application service coordinating resource resolution,
//! workspace preferences, export validation, and controlled video export.
//!
//! Desktop-only facade (`src/lib.rs`); intentionally excluded from
//! `web/crates/renderer-core`.

use crate::{
    export_control::ExportControl,
    export_progress::ProgressSink,
    render::RenderConfig,
    resource_resolver::{resolve_local_chart_resources, ResolvedChartResources, ResourceCache},
    video_export::{export_config_controlled, ExportReport},
    workspace::{default_path, WorkspacePreferences},
};
use anyhow::Result;
use std::path::PathBuf;

/// Reusable desktop service aggregating local chart resolution, preferences
/// persistence, validation, and controlled export dispatch.
#[derive(Debug)]
pub struct AppService {
    pub resources: ResourceCache,
    pub preferences_path: PathBuf,
    pub preferences: WorkspacePreferences,
}

impl AppService {
    /// Open the service at an explicit workspace preferences path.
    pub fn open(preferences_path: PathBuf) -> Result<Self> {
        let preferences = WorkspacePreferences::load(&preferences_path)?;
        Ok(Self {
            resources: ResourceCache::new(),
            preferences_path,
            preferences,
        })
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
}
