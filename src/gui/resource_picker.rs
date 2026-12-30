//! Skin, background, effects and particle dropdowns. They are always shown.
//!
//! The rules live in `crate::resource_selection`. This file keeps the picker in step with the
//! config, draws it, and shows every automatic choice as a notice.
//!
//! * Custom archive: each dropdown lists the items of its source archive, plus the Next SEKAI
//!   default and None (not for the skin). Automatic choices are resolved on every sync and shown
//!   as notices; the user's choices are kept.
//! * Bundled resources: the dropdowns list the bundled items. Nothing is written into the config
//!   until the user picks a value, and no notices are shown.

use crate::background_gen::BackgroundStyle;
use crate::render::RenderConfig;
use crate::resource_selection::{
    self as selection, ChoiceContext, NextSekaiBundle, ResourceCategory, NEXT_SEKAI_DEFAULT_NAME,
    NONE_NAME,
};
use eframe::egui;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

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

/// Bundled-resource view: the engine it was built for, the bundled files, and the items (or why
/// they could not be read).
type BundledView = (PathBuf, NextSekaiBundle, Result<ChoiceContext, String>);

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
    /// True once a custom archive has written names, so they can be cleared when it goes away.
    owns_choices: bool,
    /// Automatic notices for the current choices, shown outside the collapsing section.
    notices: Vec<String>,
    /// Bundled-resource items, read once per engine.
    bundled: Option<BundledView>,
    /// Problem found when a bundled Next SEKAI source was written, shown next to the dropdowns.
    write_error: Option<String>,
    /// Problem found when choosing the generated background's image.
    jacket_error: Option<String>,
}

/// Help for the generated background's look selector.
const STYLE_HELP: &str =
    "v3 (new UI) is the default: square, laid out with the Next SEKAI background data. v1 (old UI) is the look used before v3 existed.";

/// Name of a generated-background look in the picker.
fn style_label(style: BackgroundStyle) -> &'static str {
    match style {
        BackgroundStyle::V1 => "v1 (old UI)",
        BackgroundStyle::V3 => "v3 (new UI)",
    }
}

const GENERATE_HELP: &str = "Choose a square PNG or JPEG. Its generated background replaces the background image; the Next SEKAI default background supplies the data. Choosing None or another background turns it off.";

impl ResourcePicker {
    /// Keeps the config in step with the archive. For a custom archive: resolves each category,
    /// aligns the Next SEKAI sources, and reports notices. When the custom archive goes away it
    /// releases the names and sources the picker set. Bundled resources are never rewritten here.
    pub(super) fn sync(&mut self, config: &mut RenderConfig) {
        if !selection::needs_choices(config) {
            if self.owns_choices {
                selection::clear_choices(config);
                selection::release_next_sekai_sources(config, &mut self.owned);
                self.owns_choices = false;
            }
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

    /// Bundled items for the current engine, read on first use and again when the engine changes.
    fn bundled_view(
        &mut self,
        config: &RenderConfig,
    ) -> (NextSekaiBundle, Result<ChoiceContext, String>) {
        let engine = selection::effective_engine(config);
        if self.bundled.as_ref().map(|(cached, _, _)| cached) != Some(&engine) {
            let bundle = NextSekaiBundle::active();
            let context = selection::bundled_choice_context(&engine, &bundle)
                .map_err(|error| format!("{error:#}"));
            self.bundled = Some((engine, bundle, context));
        }
        match &self.bundled {
            Some((_, bundle, context)) => (bundle.clone(), context.clone()),
            None => (
                NextSekaiBundle::default(),
                Err("bundled resources are unavailable".into()),
            ),
        }
    }

    /// Draws the dropdowns for every category, with or without a custom archive.
    pub(super) fn ui(
        &mut self,
        ui: &mut egui::Ui,
        config: &mut RenderConfig,
        parent: Option<&winit::window::Window>,
    ) {
        self.sync(config);
        let custom = selection::needs_choices(config);
        let (bundle, context) = if custom {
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
            (NextSekaiBundle::default(), context)
        } else {
            let (bundle, context) = self.bundled_view(config);
            match context {
                Ok(context) => (bundle, context),
                Err(error) => {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        format!("The bundled resources could not be read: {error}"),
                    );
                    return;
                }
            }
        };
        if custom {
            ui.label(
                "Each category lists the items of its source archive. Next SEKAI default loads the bundled resource, with the bundled engine's name. None loads nothing for that category (not for the skin) and is used only when you choose it.",
            );
        } else {
            ui.label(
                "Bundled resources are in use. Each category lists its bundled items. Engine default uses the selected engine's name. Next SEKAI default loads the bundled resource, with the bundled engine's name. None loads nothing for that category (not for the skin).",
            );
        }
        let mut choices = selection::choices_of(config);
        let mut changed = false;
        let mut jacket_pick: Option<PathBuf> = None;
        egui::Grid::new("resource-choices")
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                for category in ResourceCategory::ALL {
                    ui.label(category.label());
                    let current = choices.get(category).map(str::to_owned);
                    let shown = match current.as_deref() {
                        Some(NONE_NAME) => "None".to_owned(),
                        Some(NEXT_SEKAI_DEFAULT_NAME) => "Next SEKAI default".to_owned(),
                        Some(name) => name.to_owned(),
                        None if custom => "Choose...".to_owned(),
                        None => "Engine default".to_owned(),
                    };
                    let mut value = current.clone();
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt(("resource-choice", category.folder()))
                            .selected_text(shown)
                            .width(260.0)
                            .show_ui(ui, |ui| {
                                if category.is_optional() {
                                    ui.selectable_value(
                                        &mut value,
                                        Some(NONE_NAME.to_owned()),
                                        "None",
                                    );
                                }
                                let next_sekai = context.catalog.next_sekai.get(&category);
                                ui.add_enabled_ui(next_sekai.is_some(), |ui| {
                                    ui.selectable_value(
                                        &mut value,
                                        Some(NEXT_SEKAI_DEFAULT_NAME.to_owned()),
                                        "Next SEKAI default",
                                    )
                                });
                                for item in context.catalog.items(category) {
                                    ui.selectable_value(&mut value, Some(item.clone()), item);
                                }
                            });
                        if category == ResourceCategory::Background
                            && crate::background_jacket::available()
                            && ui
                                .button("Generate from image...")
                                .on_hover_text(GENERATE_HELP)
                                .clicked()
                        {
                            jacket_pick = super::file_dialog(
                                "Generated background image",
                                &["png", "jpg", "jpeg"],
                                Path::new(""),
                                parent,
                            )
                            .pick_file();
                        }
                        if category == ResourceCategory::Background
                            && crate::background_jacket::available()
                        {
                            // The look of the generated background; v1 is the default.
                            let effective = config.resource_overrides.effective_background_style();
                            let mut style = effective;
                            egui::ComboBox::from_id_salt("pjsekai_background_style")
                                .selected_text(style_label(style))
                                .show_ui(ui, |ui| {
                                    for option in [BackgroundStyle::V1, BackgroundStyle::V3] {
                                        ui.selectable_value(
                                            &mut style,
                                            option,
                                            style_label(option),
                                        );
                                    }
                                })
                                .response
                                .on_hover_text(STYLE_HELP);
                            // Saved whenever a jacket is set, so the file records its look.
                            if style != effective
                                || config.resource_overrides.pjsekai_jacket.is_some()
                            {
                                config.resource_overrides.pjsekai_background_style = Some(style);
                            }
                        }
                    });
                    if value != current {
                        choices.set(category, value);
                        self.user_chosen.insert(category);
                        if category == ResourceCategory::Background {
                            // Another background or None turns the generated background off.
                            config.resource_overrides.pjsekai_jacket = None;
                        }
                        changed = true;
                    }
                    ui.end_row();
                }
            });
        if let Some(path) = jacket_pick {
            match crate::background_jacket::preflight(&path) {
                Ok(()) => {
                    if context
                        .catalog
                        .next_sekai
                        .contains_key(&ResourceCategory::Background)
                    {
                        // The generated image takes the Next SEKAI default background's data.
                        config.resource_overrides.pjsekai_background_style =
                            Some(config.resource_overrides.effective_background_style());
                        config.resource_overrides.pjsekai_jacket = Some(path);
                        choices.set(
                            ResourceCategory::Background,
                            Some(NEXT_SEKAI_DEFAULT_NAME.to_owned()),
                        );
                        self.user_chosen.insert(ResourceCategory::Background);
                        self.jacket_error = None;
                        changed = true;
                    } else {
                        self.jacket_error = Some(
                            "the Next SEKAI default background is not available, so it cannot supply the generated background's data".into(),
                        );
                    }
                }
                Err(error) => self.jacket_error = Some(format!("{error:#}")),
            }
        }
        if changed {
            selection::write_choices(config, &choices);
            if custom {
                // Applied (and sources aligned) on the next frame's sync.
                self.write_error = None;
            } else {
                // Bundled: only the Next SEKAI source is set, now, so preview and export see it.
                self.write_error =
                    selection::align_bundled_choices_with(config, &mut self.owned, &bundle)
                        .err()
                        .map(|error| format!("{error:#}"));
            }
        }
        if let Some(error) = &self.write_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        self.jacket_status_ui(ui, config);
        if custom {
            for problem in selection::choice_problems(&context.catalog, &choices) {
                ui.weak(problem);
            }
        }
    }

    /// The generated background's state: the chosen file with a turn-off control, the reason it
    /// cannot run in this build, or the last error from choosing an image.
    fn jacket_status_ui(&mut self, ui: &mut egui::Ui, config: &mut RenderConfig) {
        let Some(path) = config.resource_overrides.pjsekai_jacket.clone() else {
            if let Some(error) = &self.jacket_error {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!("Generated background: {error}"),
                );
            }
            return;
        };
        if !crate::background_jacket::available() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!(
                    "Generated background: {}",
                    crate::background_jacket::FEATURE_DISABLED_MESSAGE
                ),
            );
            return;
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        ui.horizontal(|ui| {
            ui.label(format!("Generated background from: {name}"))
                .on_hover_text(path.display().to_string());
            if ui.button("Turn off generated background").clicked() {
                config.resource_overrides.pjsekai_jacket = None;
            }
        });
        if let Some(error) = &self.jacket_error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                format!("Generated background: {error}"),
            );
        }
    }
}
