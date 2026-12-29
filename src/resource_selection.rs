//! Choices for a custom SCP resource archive.
//!
//! When the resource archive is not the bundled Next SEKAI set, the skin, background,
//! effects and particles are chosen from the items the archive actually holds. An item
//! `<name>` lives at `sonolus/<category>/<name>`; `list`/`info` and nested entries are not
//! items. Only ZIP directories are read.
//!
//! Automatic fallbacks are always reported (`describe_fallback`): the bundled Next SEKAI
//! default, None for an empty optional category, or the single item standing in for a
//! missing engine default. A choice the user makes is never a fallback.
//!
//! Mirrors `web/src/lib/renderer/resource-archive.ts` for the preselection rules.

use crate::formats::EngineMetadata;
use crate::render::{RenderConfig, ResourceOverrides};
use anyhow::{bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use zip::ZipArchive;

/// Choice that means "load nothing for this category". Only backgrounds, effects and
/// particles accept it. Stored in the ordinary name fields, so saved projects, profiles
/// and CLI flags need no new fields. The angle brackets keep it apart from item names.
pub const NONE_NAME: &str = "<none>";

/// Choice that means "use the bundled Next SEKAI default for this category". The name
/// resolves to the engine default name, and the category's source override points at the
/// bundled archive that holds it.
pub const NEXT_SEKAI_DEFAULT_NAME: &str = "<next-sekai-default>";

/// One of the four resource categories a custom archive can supply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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

    /// Label shown in the picker and in notices.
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

    /// Whether "None" is a valid choice. The skin is never None.
    pub fn is_optional(self) -> bool {
        !matches!(self, ResourceCategory::Skin)
    }
}

/// Item names an archive holds, per category, plus the categories the bundled Next SEKAI
/// default may stand in for (set by `build_choice_context`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArchiveCatalog {
    pub skins: Vec<String>,
    pub backgrounds: Vec<String>,
    pub effects: Vec<String>,
    pub particles: Vec<String>,
    pub next_sekai: Vec<ResourceCategory>,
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
        if value == NEXT_SEKAI_DEFAULT_NAME {
            return self.next_sekai.contains(&category);
        }
        self.items(category).iter().any(|item| item == value)
    }
}

/// One choice per category. `None` means the user still has to choose.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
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

/// Builds the item lists from archive entry names. Pure, so it is testable without a file.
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

/// Reads the item lists of one archive from its directory only.
pub fn read_catalog(path: &Path) -> Result<ArchiveCatalog> {
    let file =
        File::open(path).with_context(|| format!("opening resource archive {}", path.display()))?;
    let archive = ZipArchive::new(file)
        .with_context(|| format!("resource archive {} is not a ZIP", path.display()))?;
    Ok(catalog_from_entry_names(archive.file_names()))
}

/// Override slot that supplies `category`'s items, or `None` for a category that always
/// reads the main archive.
fn override_ref(overrides: &ResourceOverrides, category: ResourceCategory) -> Option<&PathBuf> {
    match category {
        ResourceCategory::Skin => overrides.skin.as_ref(),
        ResourceCategory::Background => overrides.background.as_ref(),
        ResourceCategory::Effect => overrides.effects.as_ref(),
        ResourceCategory::Particle => overrides.particles.as_ref(),
    }
}

fn override_mut(
    overrides: &mut ResourceOverrides,
    category: ResourceCategory,
) -> &mut Option<PathBuf> {
    match category {
        ResourceCategory::Skin => &mut overrides.skin,
        ResourceCategory::Background => &mut overrides.background,
        ResourceCategory::Effect => &mut overrides.effects,
        ResourceCategory::Particle => &mut overrides.particles,
    }
}

/// The archive a category's items come from: its override when set, otherwise the main archive.
pub fn category_archive<'a>(
    category: ResourceCategory,
    resources: &'a Path,
    overrides: &'a ResourceOverrides,
) -> &'a Path {
    override_ref(overrides, category)
        .map(PathBuf::as_path)
        .unwrap_or(resources)
}

/// Item lists for every category, reading each distinct archive once.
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
    // Same member lookup as `formats::load_engine`, which also accepts a single top-level folder.
    let Some(index) = crate::zip_member::select_index(
        &mut archive,
        &["engine.json", "item.json"],
        "engine package member",
    )?
    else {
        return Ok(BTreeMap::new());
    };
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut archive.by_index(index)?, &mut bytes)?;
    let metadata: EngineMetadata = serde_json::from_slice(&bytes)
        .with_context(|| format!("decoding engine metadata in {}", engine.display()))?;
    Ok(metadata.resource_defaults().into_iter().collect())
}

/// The engine whose defaults apply: the configured engine, or the active Next SEKAI engine
/// when none is configured (the fallback `apply_zero_setup_defaults` uses).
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

/// Bundled Next SEKAI archives for each category, offered only when the effective engine is
/// the bundled Next SEKAI engine and the archive exists: the skin archive for the skin, and the
/// defaults archive for background, effects and particles.
pub fn bundled_next_sekai_archives(config: &RenderConfig) -> BTreeMap<ResourceCategory, PathBuf> {
    let mut archives = BTreeMap::new();
    let Some(bundled_engine) = crate::nse_updater::resolve_active_nse_engine_path() else {
        return archives;
    };
    if !same_file(&effective_engine(config), &bundled_engine) {
        return archives;
    }
    if let Some(skin) = crate::nse_updater::resolve_active_nse_skin_path().filter(|p| p.is_file()) {
        archives.insert(ResourceCategory::Skin, skin);
    }
    if let Some(defaults) =
        crate::nse_updater::resolve_active_nse_defaults_path().filter(|p| p.is_file())
    {
        for category in [
            ResourceCategory::Background,
            ResourceCategory::Effect,
            ResourceCategory::Particle,
        ] {
            archives.insert(category, defaults.clone());
        }
    }
    archives
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || match (a.canonicalize(), b.canonicalize()) {
            (Ok(x), Ok(y)) => x == y,
            _ => false,
        }
}

/// Everything the choice rules need, read once per archive and configuration.
#[derive(Debug, Clone, Default)]
pub struct ChoiceContext {
    pub catalog: ArchiveCatalog,
    pub defaults: BTreeMap<String, String>,
    /// Bundled archive each Next SEKAI default category loads from.
    pub next_sekai_sources: BTreeMap<ResourceCategory, PathBuf>,
}

/// Overrides as the user's archive view sees them: sources the picker itself set (`owned`)
/// are removed, so the item lists still come from the custom archive.
pub fn listing_overrides(
    overrides: &ResourceOverrides,
    owned: &BTreeSet<ResourceCategory>,
) -> ResourceOverrides {
    let mut listing = overrides.clone();
    for category in owned {
        *override_mut(&mut listing, *category) = None;
    }
    listing
}

/// Builds the choice context from explicit inputs. `next_sekai_sources` are the bundled
/// archives that may stand in; a category is offered only when the user has no source
/// override of their own and the bundled archive holds the engine default name.
pub fn build_choice_context(
    resources: &Path,
    overrides: &ResourceOverrides,
    owned: &BTreeSet<ResourceCategory>,
    defaults: BTreeMap<String, String>,
    next_sekai_sources: &BTreeMap<ResourceCategory, PathBuf>,
) -> Result<ChoiceContext> {
    let listing = listing_overrides(overrides, owned);
    let mut catalog = catalog_for_config(resources, &listing)?;
    let mut sources = BTreeMap::new();
    for (category, archive) in next_sekai_sources {
        if override_ref(&listing, *category).is_some() {
            continue;
        }
        let Some(engine_default) = defaults.get(category.folder()) else {
            continue;
        };
        let Ok(bundled) = read_catalog(archive) else {
            continue;
        };
        if bundled
            .items(*category)
            .iter()
            .any(|item| item == engine_default)
        {
            catalog.next_sekai.push(*category);
            sources.insert(*category, archive.clone());
        }
    }
    Ok(ChoiceContext {
        catalog,
        defaults,
        next_sekai_sources: sources,
    })
}

/// Choice context for the configuration as it stands.
pub fn choice_context(
    config: &RenderConfig,
    owned: &BTreeSet<ResourceCategory>,
) -> Result<ChoiceContext> {
    let defaults = engine_defaults(&effective_engine(config))?;
    build_choice_context(
        &config.resources,
        &config.resource_overrides,
        owned,
        defaults,
        &bundled_next_sekai_archives(config),
    )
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

/// Source path to store with a choice. The Next SEKAI default stores no path: the bundled
/// archive is looked up again when the project is opened, so an engine update cannot leave a
/// stale path behind.
pub fn persisted_source(choice: Option<&str>, source: Option<&PathBuf>) -> Option<PathBuf> {
    if choice == Some(NEXT_SEKAI_DEFAULT_NAME) {
        None
    } else {
        source.cloned()
    }
}

/// Skin archive override (a bundled Next SEKAI skin), when one is set. Compatibility analysis
/// reads the skin from here, exactly as export does.
pub fn skin_override(config: &RenderConfig) -> Option<&Path> {
    config.resource_overrides.skin.as_deref()
}

/// Clears the picker-owned names so the bundled resources resolve exactly as before.
pub fn clear_choices(config: &mut RenderConfig) {
    write_choices(config, &ResourceChoices::default());
}

/// Resolves one category. Order: a valid previous choice; the engine default when the archive
/// has it; the only item; the Next SEKAI default for an empty category; None for an empty
/// optional category. Otherwise `None` (the user must choose).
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
    if items.is_empty() && catalog.next_sekai.contains(&category) {
        return Some(NEXT_SEKAI_DEFAULT_NAME.to_owned());
    }
    if items.is_empty() && category.is_optional() {
        return Some(NONE_NAME.to_owned());
    }
    None
}

/// Resolves every category from the context and previous choices.
pub fn resolve_choices(context: &ChoiceContext, previous: &ResourceChoices) -> ResourceChoices {
    let mut resolved = ResourceChoices::default();
    for category in ResourceCategory::ALL {
        let value = resolve_one(
            &context.catalog,
            category,
            context.defaults.get(category.folder()).map(String::as_str),
            previous.get(category),
        );
        resolved.set(category, value);
    }
    resolved
}

/// A plain-language notice for a value the automatic rules chose, or `None` when the value
/// is the engine default or otherwise not a fallback. Callers skip values the user picked.
pub fn describe_fallback(
    context: &ChoiceContext,
    category: ResourceCategory,
    value: &str,
) -> Option<String> {
    let label = category.label();
    let folder = category.folder();
    if value == NEXT_SEKAI_DEFAULT_NAME {
        return Some(format!(
            "{label}: the archive has no {folder}, so the bundled Next SEKAI default is used."
        ));
    }
    let items = context.catalog.items(category);
    if value == NONE_NAME {
        return items
            .is_empty()
            .then(|| format!("{label}: the archive has no {folder}, so None is used."));
    }
    let engine_default = context.defaults.get(folder);
    if engine_default.map(String::as_str) == Some(value) {
        return None;
    }
    Some(match engine_default {
        Some(default) => format!(
            "{label}: the engine default \"{default}\" is not in the archive, so \"{value}\" is used."
        ),
        None => format!("{label}: \"{value}\" is used because it is the only {folder} item."),
    })
}

/// Plain-language reasons the choices cannot render yet; empty when every category is valid.
pub fn choice_problems(catalog: &ArchiveCatalog, choices: &ResourceChoices) -> Vec<String> {
    let mut problems = Vec::new();
    for category in ResourceCategory::ALL {
        match choices.get(category) {
            Some(value) if catalog.accepts(category, value) => {}
            _ => {
                let items = catalog.items(category);
                if items.is_empty() {
                    problems.push(format!(
                        "The resource archive has no {}. Choose a different archive.",
                        category.folder()
                    ));
                } else {
                    let names = items.join(", ");
                    let none = if category.is_optional() {
                        ", or None"
                    } else {
                        ""
                    };
                    problems.push(format!(
                        "Choose {} from the resource archive ({names}){none}.",
                        category.phrase()
                    ));
                }
            }
        }
    }
    problems
}

/// Applies a resolved set to the config: writes the names, and sets or clears each Next SEKAI
/// source override. A source is set only when the slot is empty, and it is recorded in `owned`
/// so it is cleared later. A user-set override is never touched.
pub fn apply_choices(
    config: &mut RenderConfig,
    owned: &mut BTreeSet<ResourceCategory>,
    context: &ChoiceContext,
    resolved: &ResourceChoices,
) {
    for category in ResourceCategory::ALL {
        let wants_next_sekai = resolved.get(category) == Some(NEXT_SEKAI_DEFAULT_NAME);
        if wants_next_sekai {
            let vacant = override_ref(&config.resource_overrides, category).is_none();
            if let (true, Some(source)) = (vacant, context.next_sekai_sources.get(&category)) {
                *override_mut(&mut config.resource_overrides, category) = Some(source.clone());
                owned.insert(category);
            }
        } else if owned.remove(&category) {
            *override_mut(&mut config.resource_overrides, category) = None;
        }
    }
    write_choices(config, resolved);
}

/// Clears Next SEKAI sources the picker set, and nothing else. Used when the custom archive
/// goes away, so no stale source file stays behind.
pub fn release_next_sekai_sources(
    config: &mut RenderConfig,
    owned: &mut BTreeSet<ResourceCategory>,
) {
    for category in std::mem::take(owned) {
        *override_mut(&mut config.resource_overrides, category) = None;
    }
}

/// Fallback notices for a resolved set (used for headless runs, where nothing was chosen by hand).
pub fn fallbacks_for(
    context: &ChoiceContext,
    resolved: &ResourceChoices,
    user_chosen: &BTreeSet<ResourceCategory>,
) -> Vec<String> {
    ResourceCategory::ALL
        .into_iter()
        .filter(|category| !user_chosen.contains(category))
        .filter_map(|category| {
            resolved
                .get(category)
                .and_then(|value| describe_fallback(context, category, value))
        })
        .collect()
}

/// Picker path: resolves the custom choices in place, aligns Next SEKAI sources, and returns the
/// fallback notices. Unset categories are not an error here; `finalize_custom_choices` checks.
pub fn resolve_in_place(
    config: &mut RenderConfig,
    owned: &mut BTreeSet<ResourceCategory>,
    context: &ChoiceContext,
    user_chosen: &BTreeSet<ResourceCategory>,
) -> (ResourceChoices, Vec<String>) {
    let resolved = resolve_choices(context, &choices_of(config));
    apply_choices(config, owned, context, &resolved);
    let notices = fallbacks_for(context, &resolved, user_chosen);
    (resolved, notices)
}

/// Quick Render and queue path: resolves the custom choices of `config` in place and fails while
/// any category is still unset. Bundled resources are left untouched. Returns the notices.
pub fn finalize_custom_choices(
    config: &mut RenderConfig,
    owned: &mut BTreeSet<ResourceCategory>,
) -> Result<Vec<String>> {
    if !is_custom_archive(&config.resources) {
        return Ok(Vec::new());
    }
    let context = choice_context(config, owned)?;
    let (resolved, notices) = resolve_in_place(config, owned, &context, &BTreeSet::new());
    let problems = choice_problems(&context.catalog, &resolved);
    if !problems.is_empty() {
        bail!("{}", problems.join(" "));
    }
    Ok(notices)
}

/// Headless (CLI) path. A name given explicitly must exist in the archive, or it is an error.
/// Categories with no name are resolved automatically, and each automatic fallback is returned
/// as a notice for stderr. An unresolvable skin is an error that lists its items. Nothing is
/// persisted.
pub fn finalize_headless(config: &mut RenderConfig) -> Result<Vec<String>> {
    if !is_custom_archive(&config.resources) {
        return Ok(Vec::new());
    }
    let mut owned = BTreeSet::new();
    let context = choice_context(config, &owned)?;
    let explicit = choices_of(config);
    for category in ResourceCategory::ALL {
        if let Some(value) = explicit.get(category) {
            if !context.catalog.accepts(category, value) {
                bail!(
                    "{} \"{value}\" is not in the resource archive {}",
                    category.label(),
                    config.resources.display()
                );
            }
        }
    }
    let resolved = resolve_choices(&context, &explicit);
    let auto: BTreeSet<ResourceCategory> = ResourceCategory::ALL
        .into_iter()
        .filter(|category| explicit.get(*category).is_some())
        .collect();
    // Only the skin is required here. An optional category that cannot be resolved keeps the
    // pre-existing headless behaviour: the engine default name, which optional loaders tolerate.
    if !context.catalog.accepts(
        ResourceCategory::Skin,
        resolved.skin.as_deref().unwrap_or_default(),
    ) {
        if let Some(problem) = choice_problems(&context.catalog, &resolved)
            .into_iter()
            .next()
        {
            bail!("{problem}");
        }
    }
    let notices = fallbacks_for(&context, &resolved, &auto);
    apply_choices(config, &mut owned, &context, &resolved);
    Ok(notices)
}

#[cfg(test)]
#[path = "resource_selection/tests.rs"]
mod tests;
