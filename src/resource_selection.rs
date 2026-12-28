//! Choices for a custom SCP resource archive.
//!
//! When the resource archive the user picked is not the bundled Next SEKAI set, the
//! skin, background, effects and particles are chosen from the items the archive
//! actually holds, whether or not the engine's default names are present. An item
//! `<name>` lives at `sonolus/<category>/<name>`; `list`/`info` entries and nested
//! entries are not items. Only the ZIP central directory is read.
//!
//! Mirrors `web/src/lib/renderer/resource-archive.ts`: the same preselection rules,
//! with the native sentinel [`NONE_NAME`] for "load nothing".

use crate::formats::EngineMetadata;
use crate::render::{RenderConfig, ResourceOverrides};
use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use zip::ZipArchive;

/// Choice that means "load nothing for this category". Only backgrounds, effects and
/// particles accept it; the skin is always required.
///
/// It is stored in the ordinary name fields (`ResourceOverrides::{background,effect,particle}_name`)
/// so saved projects, profiles and CLI flags need no new fields. Absent fields keep their
/// meaning (engine default). The angle brackets keep it apart from any real item name.
pub const NONE_NAME: &str = "<none>";

/// One of the four resource categories a custom archive can supply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceCategory {
    Skin,
    Background,
    Effect,
    Particle,
}

impl ResourceCategory {
    pub const ALL: [ResourceCategory; 4] = [
        ResourceCategory::Skin,
        ResourceCategory::Background,
        ResourceCategory::Effect,
        ResourceCategory::Particle,
    ];

    /// Folder under `sonolus/` and key in the engine metadata defaults.
    pub fn folder(self) -> &'static str {
        match self {
            ResourceCategory::Skin => "skins",
            ResourceCategory::Background => "backgrounds",
            ResourceCategory::Effect => "effects",
            ResourceCategory::Particle => "particles",
        }
    }

    /// Label shown in the picker.
    pub fn label(self) -> &'static str {
        match self {
            ResourceCategory::Skin => "Skin",
            ResourceCategory::Background => "Background",
            ResourceCategory::Effect => "Effects",
            ResourceCategory::Particle => "Particles",
        }
    }

    /// Phrase used in messages, such as "Choose a skin".
    pub fn phrase(self) -> &'static str {
        match self {
            ResourceCategory::Skin => "a skin",
            ResourceCategory::Background => "a background",
            ResourceCategory::Effect => "effects",
            ResourceCategory::Particle => "particles",
        }
    }

    /// Whether "None" is a valid choice.
    pub fn is_optional(self) -> bool {
        !matches!(self, ResourceCategory::Skin)
    }
}

/// Item names an archive holds, per category, sorted and de-duplicated.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArchiveCatalog {
    pub skins: Vec<String>,
    pub backgrounds: Vec<String>,
    pub effects: Vec<String>,
    pub particles: Vec<String>,
}

impl ArchiveCatalog {
    pub fn items(&self, category: ResourceCategory) -> &[String] {
        match category {
            ResourceCategory::Skin => &self.skins,
            ResourceCategory::Background => &self.backgrounds,
            ResourceCategory::Effect => &self.effects,
            ResourceCategory::Particle => &self.particles,
        }
    }

    fn items_mut(&mut self, category: ResourceCategory) -> &mut Vec<String> {
        match category {
            ResourceCategory::Skin => &mut self.skins,
            ResourceCategory::Background => &mut self.backgrounds,
            ResourceCategory::Effect => &mut self.effects,
            ResourceCategory::Particle => &mut self.particles,
        }
    }

    /// Whether `value` is a legal choice for `category` in this catalog.
    pub fn accepts(&self, category: ResourceCategory, value: &str) -> bool {
        if value == NONE_NAME {
            return category.is_optional();
        }
        self.items(category).iter().any(|item| item == value)
    }
}

/// One choice per category. `None` means the user still has to choose.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResourceChoices {
    pub skin: Option<String>,
    pub background: Option<String>,
    pub effect: Option<String>,
    pub particle: Option<String>,
}

impl ResourceChoices {
    pub fn get(&self, category: ResourceCategory) -> Option<&str> {
        match category {
            ResourceCategory::Skin => self.skin.as_deref(),
            ResourceCategory::Background => self.background.as_deref(),
            ResourceCategory::Effect => self.effect.as_deref(),
            ResourceCategory::Particle => self.particle.as_deref(),
        }
    }

    pub fn set(&mut self, category: ResourceCategory, value: Option<String>) {
        match category {
            ResourceCategory::Skin => self.skin = value,
            ResourceCategory::Background => self.background = value,
            ResourceCategory::Effect => self.effect = value,
            ResourceCategory::Particle => self.particle = value,
        }
    }
}

/// Builds the catalog from archive entry names. Pure, so it is testable without a file.
pub fn catalog_from_entry_names<'a>(names: impl IntoIterator<Item = &'a str>) -> ArchiveCatalog {
    let mut sets: BTreeMap<&'static str, BTreeSet<String>> = BTreeMap::new();
    for name in names {
        let Some(rest) = name.strip_prefix("sonolus/") else {
            continue;
        };
        let Some((folder, item)) = rest.split_once('/') else {
            continue;
        };
        if item.is_empty() || item.contains('/') || item == "list" || item == "info" {
            continue;
        }
        for category in ResourceCategory::ALL {
            if folder == category.folder() {
                sets.entry(category.folder())
                    .or_default()
                    .insert(item.to_owned());
            }
        }
    }
    let mut catalog = ArchiveCatalog::default();
    for category in ResourceCategory::ALL {
        let items = sets
            .remove(category.folder())
            .map(|set| set.into_iter().collect())
            .unwrap_or_default();
        *catalog.items_mut(category) = items;
    }
    catalog
}

/// Reads the item catalog of one archive from its directory only.
pub fn read_catalog(path: &Path) -> Result<ArchiveCatalog> {
    let file =
        File::open(path).with_context(|| format!("opening resource archive {}", path.display()))?;
    let archive = ZipArchive::new(file)
        .with_context(|| format!("resource archive {} is not a ZIP", path.display()))?;
    Ok(catalog_from_entry_names(archive.file_names()))
}

/// The archive a category's items come from: its per-category override file when one is
/// set, otherwise the main resource archive.
pub fn category_archive<'a>(
    category: ResourceCategory,
    resources: &'a Path,
    overrides: &'a ResourceOverrides,
) -> &'a Path {
    let specific = match category {
        ResourceCategory::Skin => None,
        ResourceCategory::Background => overrides.background.as_deref(),
        ResourceCategory::Effect => overrides.effects.as_deref(),
        ResourceCategory::Particle => overrides.particles.as_deref(),
    };
    specific.unwrap_or(resources)
}

/// Catalog for every category, reading each distinct archive once.
pub fn catalog_for_config(
    resources: &Path,
    overrides: &ResourceOverrides,
) -> Result<ArchiveCatalog> {
    let mut read: BTreeMap<PathBuf, ArchiveCatalog> = BTreeMap::new();
    let mut catalog = ArchiveCatalog::default();
    for category in ResourceCategory::ALL {
        let source = category_archive(category, resources, overrides);
        if !read.contains_key(source) {
            read.insert(source.to_path_buf(), read_catalog(source)?);
        }
        let from_source = &read[source];
        *catalog.items_mut(category) = from_source.items(category).to_vec();
    }
    Ok(catalog)
}

/// Engine default names keyed by category folder (`skins`, `backgrounds`, ...).
/// Reads `engine.json` only. An engine that is not a ZIP, or has no metadata, has none.
pub fn engine_defaults(engine: &Path) -> Result<BTreeMap<String, String>> {
    if !engine.is_file() {
        return Ok(BTreeMap::new());
    }
    let file =
        File::open(engine).with_context(|| format!("opening engine {}", engine.display()))?;
    let Ok(mut archive) = ZipArchive::new(file) else {
        return Ok(BTreeMap::new());
    };
    let member = ["engine.json", "item.json"]
        .into_iter()
        .find_map(|name| archive.by_name(name).ok().map(|_| name));
    let Some(member) = member else {
        return Ok(BTreeMap::new());
    };
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut archive.by_name(member)?, &mut bytes)?;
    let metadata: EngineMetadata = serde_json::from_slice(&bytes)
        .with_context(|| format!("decoding engine metadata in {}", engine.display()))?;
    Ok(metadata.resource_defaults().into_iter().collect())
}

/// The engine whose defaults apply: the configured engine, or the active Next SEKAI engine
/// when none is configured (the same fallback `apply_zero_setup_defaults` uses).
pub fn effective_engine(config: &RenderConfig) -> PathBuf {
    if config.engine.as_os_str().is_empty() {
        crate::nse_updater::resolve_active_nse_engine_path().unwrap_or_default()
    } else {
        config.engine.clone()
    }
}

/// Whether `resources` is a custom archive (not the bundled active Next SEKAI skin).
pub fn is_custom_archive(resources: &Path) -> bool {
    !resources.as_os_str().is_empty() && !crate::nse_updater::is_active_nse_skin_path(resources)
}

/// Current choices carried by a render config.
pub fn choices_of(config: &RenderConfig) -> ResourceChoices {
    ResourceChoices {
        skin: config.skin.clone(),
        background: config.resource_overrides.background_name.clone(),
        effect: config.resource_overrides.effect_name.clone(),
        particle: config.resource_overrides.particle_name.clone(),
    }
}

/// Writes choices into a render config. A `None` choice clears the field.
pub fn write_choices(config: &mut RenderConfig, choices: &ResourceChoices) {
    config.skin = choices.skin.clone();
    config.resource_overrides.background_name = choices.background.clone();
    config.resource_overrides.effect_name = choices.effect.clone();
    config.resource_overrides.particle_name = choices.particle.clone();
}

/// Clears the picker-owned names so the bundled resources resolve exactly as before.
pub fn clear_choices(config: &mut RenderConfig) {
    write_choices(config, &ResourceChoices::default());
}

/// Resolves one category. Order: a valid previous choice, the engine default when the
/// archive has it, the only item, then "None" for an optional category with no items.
/// Otherwise `None` (the user must choose).
fn resolve_one(
    catalog: &ArchiveCatalog,
    category: ResourceCategory,
    engine_default: Option<&str>,
    previous: Option<&str>,
) -> Option<String> {
    if let Some(kept) = previous.filter(|value| catalog.accepts(category, value)) {
        return Some(kept.to_owned());
    }
    let items = catalog.items(category);
    if let Some(default) = engine_default.filter(|default| items.iter().any(|item| item == default))
    {
        return Some(default.to_owned());
    }
    if let [only] = items {
        return Some(only.clone());
    }
    if items.is_empty() && category.is_optional() {
        return Some(NONE_NAME.to_owned());
    }
    None
}

/// Resolves every category from the catalog, engine defaults and previous choices.
pub fn resolve_choices(
    catalog: &ArchiveCatalog,
    defaults: &BTreeMap<String, String>,
    previous: &ResourceChoices,
) -> ResourceChoices {
    let mut resolved = ResourceChoices::default();
    for category in ResourceCategory::ALL {
        let value = resolve_one(
            catalog,
            category,
            defaults.get(category.folder()).map(String::as_str),
            previous.get(category),
        );
        resolved.set(category, value);
    }
    resolved
}

/// Categories whose choice is unset or not in the archive, with the reason as one message each.
pub fn choice_problems(catalog: &ArchiveCatalog, choices: &ResourceChoices) -> Vec<String> {
    let mut problems = Vec::new();
    for category in ResourceCategory::ALL {
        match choices.get(category) {
            Some(value) if catalog.accepts(category, value) => {}
            _ if category == ResourceCategory::Skin && catalog.skins.is_empty() => {
                problems.push(
                    "The resource archive has no skins. Choose a different archive.".to_owned(),
                );
            }
            _ if category == ResourceCategory::Skin => {
                problems.push("Choose a skin from the resource archive.".to_owned());
            }
            _ => problems.push(format!(
                "Choose {} from the resource archive, or None.",
                category.phrase()
            )),
        }
    }
    problems
}

/// Resolves the custom choices of `config` in place and fails while any category is still unset.
/// Bundled resources (`!is_custom_archive`) are left untouched.
pub fn finalize_custom_choices(config: &mut RenderConfig) -> Result<()> {
    if !is_custom_archive(&config.resources) {
        return Ok(());
    }
    let catalog = catalog_for_config(&config.resources, &config.resource_overrides)?;
    let defaults = engine_defaults(&effective_engine(config))?;
    let resolved = resolve_choices(&catalog, &defaults, &choices_of(config));
    write_choices(config, &resolved);
    let problems = choice_problems(&catalog, &resolved);
    if !problems.is_empty() {
        bail!("{}", problems.join(" "));
    }
    Ok(())
}

#[cfg(test)]
#[path = "resource_selection/tests.rs"]
mod tests;
