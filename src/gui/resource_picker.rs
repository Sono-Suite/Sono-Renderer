//! Skin, background, effects and particle dropdowns for a custom resource archive.
//!
//! The rules live in `crate::resource_selection`. This file keeps the picker in step with
//! the config, draws it, and shows every automatic fallback as a notice. The picker is
//! active only for a custom archive, so bundled resources keep the engine defaults and the
//! text fields they always had.

use crate::render::RenderConfig;
use crate::resource_selection::{
    self as selection, ChoiceContext, ResourceCategory, NEXT_SEKAI_DEFAULT_NAME, NONE_NAME,
};
use eframe::egui;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Inputs the item lists and sources depend on. A change to any of them rebuilds the context.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ContextKey {
    resources: PathBuf,
    skin: Option<PathBuf>,
    particles: Option<PathBuf>,
    effects: Option<PathBuf>,
    background: Option<PathBuf>,
    engine: PathBuf,
    owned: BTreeSet<ResourceCategory>,
}

#[derive(Default)]
pub(super) struct ResourcePicker {
    key: Option<ContextKey>,
    context: Option<ChoiceContext>,
    error: Option<String>,
    /// Categories whose value the user picked. Their values are never reported as fallbacks.
    user_chosen: BTreeSet<ResourceCategory>,
    /// Archive and engine the `user_chosen` set belongs to. A change to either resets it.
    archive_key: Option<(PathBuf, PathBuf)>,
    /// Sources the picker set (Next SEKAI defaults), cleared again when they are no longer used.
    owned: BTreeSet<ResourceCategory>,
    /// True once the picker has written names, so they can be cleared when the archive goes away.
    owns_choices: bool,
    /// Automatic fallbacks for the current choices, shown outside the collapsing section.
    notices: Vec<String>,
}

impl ResourcePicker {
    /// Keeps the config in step with the archive. Resolves each category, aligns the Next SEKAI
    /// sources, and releases sources and names the picker set once the archive is not custom.
    pub(super) fn sync(&mut self, config: &mut RenderConfig) {
        if !selection::is_custom_archive(&config.resources) {
            if self.owns_choices {
                selection::clear_choices(config);
                self.owns_choices = false;
            }
            selection::release_next_sekai_sources(config, &mut self.owned);
            self.key = None;
            self.context = None;
            self.error = None;
            self.user_chosen.clear();
            self.archive_key = None;
            self.notices.clear();
            return;
        }
        let archive_key = (
            config.resources.clone(),
            selection::effective_engine(config),
        );
        if self.archive_key.as_ref() != Some(&archive_key) {
            self.archive_key = Some(archive_key.clone());
            self.user_chosen.clear();
        }
        let key = ContextKey {
            resources: config.resources.clone(),
            skin: config.resource_overrides.skin.clone(),
            particles: config.resource_overrides.particles.clone(),
            effects: config.resource_overrides.effects.clone(),
            background: config.resource_overrides.background.clone(),
            engine: archive_key.1.clone(),
            owned: self.owned.clone(),
        };
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            match selection::choice_context(config, &self.owned) {
                Ok(context) => {
                    self.context = Some(context);
                    self.error = None;
                }
                Err(error) => {
                    self.context = None;
                    self.error = Some(format!("{error:#}"));
                    self.notices.clear();
                    return;
                }
            }
        }
        let Some(context) = self.context.as_ref() else {
            return;
        };
        let (_, notices) =
            selection::resolve_in_place(config, &mut self.owned, context, &self.user_chosen);
        self.notices = notices;
        self.owns_choices = true;
    }

    /// Next SEKAI sources the picker set, for the validation path to reproduce exactly.
    pub(super) fn owned(&self) -> BTreeSet<ResourceCategory> {
        self.owned.clone()
    }

    /// Draws the notices. Called outside the collapsing section so they stay visible.
    pub(super) fn notices_ui(&self, ui: &mut egui::Ui) {
        for notice in &self.notices {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("Automatic choice: {notice}"),
            );
        }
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
        let Some(context) = self.context.clone() else {
            return;
        };
        ui.label(
            "Items come from the custom resource archive. None loads nothing for that category. The Next SEKAI default loads the bundled resource.",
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
                        Some(NEXT_SEKAI_DEFAULT_NAME) => "Next SEKAI default".to_owned(),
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
                            if context.catalog.next_sekai.contains(&category) {
                                ui.selectable_value(
                                    &mut value,
                                    Some(NEXT_SEKAI_DEFAULT_NAME.to_owned()),
                                    "Next SEKAI default",
                                );
                            }
                            for item in context.catalog.items(category) {
                                ui.selectable_value(&mut value, Some(item.clone()), item);
                            }
                        });
                    if value != current {
                        choices.set(category, value);
                        self.user_chosen.insert(category);
                        changed = true;
                    }
                    ui.end_row();
                }
            });
        if changed {
            selection::write_choices(config, &choices);
            // Applied (and sources aligned) on the next frame's sync.
        }
        for problem in selection::choice_problems(&context.catalog, &choices) {
            ui.weak(problem);
        }
    }
}
