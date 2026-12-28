//! Skin, background, effects and particle dropdowns for a custom resource archive.
//!
//! The rules live in `crate::resource_selection`; this file only keeps the picker in step
//! with the config and draws it. The picker is active only for a custom archive, so bundled
//! resources keep the engine defaults and the text fields they always had.

use crate::render::RenderConfig;
use crate::resource_selection::{self as selection, ResourceCategory, NONE_NAME};
use eframe::egui;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Inputs the catalog depends on. A change to any of them reads the archives again.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CatalogKey {
    resources: PathBuf,
    particles: Option<PathBuf>,
    effects: Option<PathBuf>,
    background: Option<PathBuf>,
    engine: PathBuf,
}

#[derive(Default)]
pub(super) struct ResourcePicker {
    key: Option<CatalogKey>,
    catalog: Option<selection::ArchiveCatalog>,
    defaults: BTreeMap<String, String>,
    error: Option<String>,
    /// True once the picker has written names, so they can be cleared when the archive goes away.
    owns_choices: bool,
}

impl ResourcePicker {
    /// Keeps the config's names in step with the archive: resolves each category, writes
    /// the result back, and clears picker-owned names once the archive is no longer custom.
    pub(super) fn sync(&mut self, config: &mut RenderConfig) {
        if !selection::is_custom_archive(&config.resources) {
            if self.owns_choices {
                selection::clear_choices(config);
                self.owns_choices = false;
            }
            self.key = None;
            self.catalog = None;
            self.defaults.clear();
            self.error = None;
            return;
        }
        let key = CatalogKey {
            resources: config.resources.clone(),
            particles: config.resource_overrides.particles.clone(),
            effects: config.resource_overrides.effects.clone(),
            background: config.resource_overrides.background.clone(),
            engine: selection::effective_engine(config),
        };
        if self.key.as_ref() != Some(&key) {
            let loaded =
                selection::catalog_for_config(&config.resources, &config.resource_overrides)
                    .and_then(|catalog| Ok((catalog, selection::engine_defaults(&key.engine)?)));
            self.key = Some(key);
            match loaded {
                Ok((catalog, defaults)) => {
                    self.catalog = Some(catalog);
                    self.defaults = defaults;
                    self.error = None;
                }
                Err(error) => {
                    self.catalog = None;
                    self.defaults.clear();
                    self.error = Some(format!("{error:#}"));
                    return;
                }
            }
        }
        let Some(catalog) = self.catalog.as_ref() else {
            return;
        };
        let resolved =
            selection::resolve_choices(catalog, &self.defaults, &selection::choices_of(config));
        selection::write_choices(config, &resolved);
        self.owns_choices = true;
    }

    /// Draws the dropdowns. Nothing is drawn for a bundled or absent archive.
    pub(super) fn ui(&mut self, ui: &mut egui::Ui, config: &mut RenderConfig) {
        if !selection::is_custom_archive(&config.resources) {
            return;
        }
        self.sync(config);
        if let Some(error) = &self.error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("The resource archive could not be read: {error}"),
            );
            return;
        }
        let Some(catalog) = self.catalog.clone() else {
            return;
        };
        ui.label(
            "Items come from the custom resource archive. None loads nothing for that category; the skin is always required.",
        );
        let mut choices = selection::choices_of(config);
        let mut changed = false;
        egui::Grid::new("custom-resource-choices")
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                for category in ResourceCategory::ALL {
                    ui.label(category.label());
                    let current = choices.get(category).map(str::to_owned);
                    let shown = match current.as_deref() {
                        Some(NONE_NAME) => "None".to_owned(),
                        Some(name) => name.to_owned(),
                        None => "Choose...".to_owned(),
                    };
                    let mut value = current.clone();
                    egui::ComboBox::from_id_salt(("custom-resource", category.folder()))
                        .selected_text(shown)
                        .width(260.0)
                        .show_ui(ui, |ui| {
                            if category.is_optional() {
                                ui.selectable_value(&mut value, Some(NONE_NAME.to_owned()), "None");
                            }
                            for item in catalog.items(category) {
                                ui.selectable_value(&mut value, Some(item.clone()), item);
                            }
                        });
                    if value != current {
                        choices.set(category, value);
                        changed = true;
                    }
                    ui.end_row();
                }
            });
        if changed {
            selection::write_choices(config, &choices);
        }
        for problem in selection::choice_problems(&catalog, &choices) {
            ui.weak(problem);
        }
    }
}
