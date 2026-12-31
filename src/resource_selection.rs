//! Choices for resource categories: skin, background, effects and particles.
//!
//! A category's items come from its source archive: the custom `.scp` for a custom archive,
//! or the bundled Next SEKAI files for the bundled resources. An item `<name>` lives at
//! `sonolus/<category>/<name>`; `list`/`info` and nested entries are not items. Only ZIP
//! directories are read.
//!
//! Every category offers the Next SEKAI default (the name and file come from the BUNDLED
//! Next SEKAI engine, never from the selected engine), None (never for the skin), and the
//! items of its source archive. None is only ever an explicit user choice: no automatic path
//! selects it, and an empty category falls back to the Next SEKAI default instead.
//!
//! Automatic order: a kept valid previous choice; the selected engine's default when the
//! archive holds it; the only item; the Next SEKAI default when the category is empty. An
//! archive with several items and no engine default is left to the user in the GUI, and the
//! headless path uses the Next SEKAI default with a notice. Every automatic choice is reported
//! (`describe_fallback`). A missing bundled file is an error, never a silent None.
//!
//! The bundled Next SEKAI engine and resources with no custom archive are the normal default:
//! they produce no notices and write no values unless the user picks one.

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
/// It is only ever an explicit user choice.
pub const NONE_NAME: &str = "<none>";

/// Choice that means "use the bundled Next SEKAI default for this category". The name resolves
/// to the bundled Next SEKAI engine's default (`next_sekai_name_in`), never the selected
/// engine's. The category's source override points at the bundled archive that holds it.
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

/// Item names an archive holds, per category, plus the Next SEKAI default offered per category.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArchiveCatalog {
    pub skins: Vec<String>,
    pub backgrounds: Vec<String>,
    pub effects: Vec<String>,
    pub particles: Vec<String>,
    /// Categories whose Next SEKAI default is offered, with the bundled item name it selects.
    pub next_sekai: BTreeMap<ResourceCategory, String>,
    /// Why the Next SEKAI default is not offered for a category (for example, the bundled file
    /// is missing). Reported instead of a silent None when the category needs it.
    pub next_sekai_unavailable: BTreeMap<ResourceCategory, String>,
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
            return self.next_sekai.contains_key(&category);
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

/// The bundled Next SEKAI files the Next SEKAI default is read from. A `None` path means the
/// file is missing or unreadable; the Next SEKAI default for a category then fails with an error.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NextSekaiBundle {
    pub engine: Option<PathBuf>,
    pub skin: Option<PathBuf>,
    pub defaults: Option<PathBuf>,
}

impl NextSekaiBundle {
    /// The bundled files as the application resolves them (cache, bundled folder, or embedded).
    pub fn active() -> Self {
        Self {
            engine: crate::nse_updater::resolve_active_nse_engine_path().filter(|p| p.is_file()),
            skin: crate::nse_updater::resolve_active_nse_skin_path().filter(|p| p.is_file()),
            defaults: crate::nse_updater::resolve_active_nse_defaults_path()
                .filter(|p| p.is_file()),
        }
    }

    /// Bundled archive that supplies `category`, with the file's role for messages.
    fn source(&self, category: ResourceCategory) -> (Option<&PathBuf>, &'static str) {
        match category {
            ResourceCategory::Skin => (self.skin.as_ref(), "skin"),
            _ => (self.defaults.as_ref(), "defaults"),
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

/// Name of the Next SEKAI default for `category`, read from the bundled Next SEKAI files: the
/// bundled engine's declared default when the bundled archive holds it, otherwise the only item
/// of the bundled archive. A missing or unreadable bundled file, or no unambiguous name, is an error.
pub fn next_sekai_name_in(bundle: &NextSekaiBundle, category: ResourceCategory) -> Result<String> {
    let folder = category.folder();
    let (source, file) = bundle.source(category);
    let Some(source) = source else {
        bail!(
            "the bundled Next SEKAI {file} file, which supplies the Next SEKAI default for {folder}, is missing or unreadable"
        );
    };
    let Some(engine) = bundle.engine.as_ref() else {
        bail!(
            "the bundled Next SEKAI engine is missing or unreadable, so the Next SEKAI default for {folder} cannot be named"
        );
    };
    let catalog = read_catalog(source).with_context(|| {
        format!(
            "reading the bundled Next SEKAI {file} file {}",
            source.display()
        )
    })?;
    let items = catalog.items(category);
    let declared = engine_defaults(engine)?.remove(folder);
    if let Some(name) = declared
        .as_ref()
        .filter(|name| items.iter().any(|item| item == *name))
    {
        return Ok(name.clone());
    }
    if let [only] = items {
        return Ok(only.clone());
    }
    let declared =
        declared.map_or_else(|| "none declared".to_owned(), |name| format!("\"{name}\""));
    bail!(
        "the bundled Next SEKAI {file} file {} holds no bundled {folder} default ({declared}) and more than one {folder} item",
        source.display()
    )
}

/// `next_sekai_name_in` using the active bundled files.
pub fn next_sekai_name(category: ResourceCategory) -> Result<String> {
    next_sekai_name_in(&NextSekaiBundle::active(), category)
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

fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || match (a.canonicalize(), b.canonicalize()) {
            (Ok(x), Ok(y)) => x == y,
            _ => false,
        }
}

/// Whether the choice rules and picker apply to `config` with the active bundled files.
pub fn needs_choices(config: &RenderConfig) -> bool {
    // Finding the bundle reads files; nothing to choose needs none of it.
    if config.resources.as_os_str().is_empty() {
        return false;
    }
    needs_choices_with(config, &NextSekaiBundle::active())
}

/// Whether the choice rules apply: a custom archive, or any non-bundled engine with resources.
/// Only the bundled engine with the bundled resources is untouched, and an empty engine or
/// resource path is the bundled default.
pub fn needs_choices_with(config: &RenderConfig, bundle: &NextSekaiBundle) -> bool {
    if config.resources.as_os_str().is_empty() {
        return false;
    }
    let bundled_resources = crate::nse_updater::is_active_nse_skin_path(&config.resources)
        || bundle
            .skin
            .as_deref()
            .is_some_and(|skin| same_file(&config.resources, skin));
    let bundled_engine = config.engine.as_os_str().is_empty()
        || bundle
            .engine
            .as_deref()
            .is_some_and(|engine| same_file(&config.engine, engine));
    !bundled_resources || !bundled_engine
}

/// Skin archive override (a bundled Next SEKAI skin), when one is set. Compatibility analysis
/// reads the skin from here, exactly as export does.
pub fn skin_override(config: &RenderConfig) -> Option<&Path> {
    config.resource_overrides.skin.as_deref()
}

/// Everything the choice rules need, read once per archive and configuration.
#[derive(Debug, Clone, Default)]
pub struct ChoiceContext {
    pub catalog: ArchiveCatalog,
    /// Engine default names of the selected engine, keyed by category folder.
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

/// Records the Next SEKAI default for `category` in `catalog`, or why it is unavailable.
fn offer_next_sekai(
    bundle: &NextSekaiBundle,
    category: ResourceCategory,
    catalog: &mut ArchiveCatalog,
    sources: &mut BTreeMap<ResourceCategory, PathBuf>,
) {
    match next_sekai_name_in(bundle, category) {
        Ok(name) => {
            catalog.next_sekai.insert(category, name);
            if let (Some(source), _) = bundle.source(category) {
                sources.insert(category, source.clone());
            }
        }
        Err(error) => {
            catalog
                .next_sekai_unavailable
                .insert(category, format!("{error:#}"));
        }
    }
}

/// Builds the choice context from explicit inputs. The Next SEKAI default is offered for a
/// category unless the user has a source override of their own for it (that override supplies
/// the items, and the Next SEKAI default would replace it).
pub fn build_choice_context(
    resources: &Path,
    overrides: &ResourceOverrides,
    owned: &BTreeSet<ResourceCategory>,
    defaults: BTreeMap<String, String>,
    bundle: &NextSekaiBundle,
) -> Result<ChoiceContext> {
    let listing = listing_overrides(overrides, owned);
    let mut catalog = catalog_for_config(resources, &listing)?;
    let mut sources = BTreeMap::new();
    for category in ResourceCategory::ALL {
        if override_ref(&listing, category)
            .is_some_and(|path| bundle.source(category).0 != Some(path))
        {
            continue;
        }
        offer_next_sekai(bundle, category, &mut catalog, &mut sources);
    }
    Ok(ChoiceContext {
        catalog,
        defaults,
        next_sekai_sources: sources,
    })
}

/// Choice context for the bundled resources (no custom archive): items come from the bundled
/// Next SEKAI skin and defaults files, and the engine defaults come from `engine`.
pub fn bundled_choice_context(engine: &Path, bundle: &NextSekaiBundle) -> Result<ChoiceContext> {
    let defaults = engine_defaults(engine)?;
    let mut catalog = ArchiveCatalog::default();
    if let Some(skin) = &bundle.skin {
        catalog.skins = read_catalog(skin)?.skins;
    }
    if let Some(defaults_archive) = &bundle.defaults {
        let read = read_catalog(defaults_archive)?;
        catalog.backgrounds = read.backgrounds;
        catalog.effects = read.effects;
        catalog.particles = read.particles;
    }
    let mut sources = BTreeMap::new();
    for category in ResourceCategory::ALL {
        offer_next_sekai(bundle, category, &mut catalog, &mut sources);
    }
    Ok(ChoiceContext {
        catalog,
        defaults,
        next_sekai_sources: sources,
    })
}

/// Choice context for the configuration as it stands, with an explicit bundle.
pub fn choice_context_with(
    config: &RenderConfig,
    owned: &BTreeSet<ResourceCategory>,
    bundle: &NextSekaiBundle,
) -> Result<ChoiceContext> {
    let defaults = engine_defaults(&effective_engine(config))?;
    build_choice_context(
        &config.resources,
        &config.resource_overrides,
        owned,
        defaults,
        bundle,
    )
}

/// Choice context for the configuration as it stands, with the active bundled files.
pub fn choice_context(
    config: &RenderConfig,
    owned: &BTreeSet<ResourceCategory>,
) -> Result<ChoiceContext> {
    choice_context_with(config, owned, &NextSekaiBundle::active())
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

/// Clears the picker-owned names so the bundled resources resolve exactly as before.
pub fn clear_choices(config: &mut RenderConfig) {
    write_choices(config, &ResourceChoices::default());
}

/// Resolves one category. Order: a valid previous choice; the selected engine's default when
/// the archive has it; the only item; the Next SEKAI default when the category is empty. Headless
/// use also takes the Next SEKAI default for several items with no engine default. Otherwise
/// `None`: the user must choose (never None for an empty optional category).
fn resolve_one(
    catalog: &ArchiveCatalog,
    category: ResourceCategory,
    engine_default: Option<&str>,
    previous: Option<&str>,
    headless: bool,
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
    if (items.is_empty() || headless) && catalog.next_sekai.contains_key(&category) {
        return Some(NEXT_SEKAI_DEFAULT_NAME.to_owned());
    }
    None
}

/// Resolves every category from the context and previous choices. `headless` selects the CLI
/// rules (see `resolve_one`).
pub fn resolve_choices(
    context: &ChoiceContext,
    previous: &ResourceChoices,
    headless: bool,
) -> ResourceChoices {
    let mut resolved = ResourceChoices::default();
    for category in ResourceCategory::ALL {
        let value = resolve_one(
            &context.catalog,
            category,
            context.defaults.get(category.folder()).map(String::as_str),
            previous.get(category),
            headless,
        );
        resolved.set(category, value);
    }
    resolved
}

/// A plain-language notice for a value the automatic rules chose, or `None` when the value is
/// the engine default, the user's own choice, or None (None is never automatic).
pub fn describe_fallback(
    context: &ChoiceContext,
    category: ResourceCategory,
    value: &str,
) -> Option<String> {
    let label = category.label();
    let folder = category.folder();
    if value == NEXT_SEKAI_DEFAULT_NAME {
        let name = context.catalog.next_sekai.get(&category)?;
        let reason = if context.catalog.items(category).is_empty() {
            format!("the archive has no {folder}")
        } else {
            format!("the archive has several {folder} and none is the engine default")
        };
        return Some(format!(
            "{label}: {reason}, so the bundled Next SEKAI default \"{name}\" is used."
        ));
    }
    if value == NONE_NAME {
        return None;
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
        if let Some(value) = choices.get(category) {
            if catalog.accepts(category, value) {
                continue;
            }
        }
        let items = catalog.items(category);
        if items.is_empty() {
            if let Some(reason) = catalog.next_sekai_unavailable.get(&category) {
                problems.push(format!(
                    "{label}: the Next SEKAI default is unavailable: {reason}",
                    label = category.label()
                ));
            } else {
                problems.push(format!(
                    "The resource archive has no {}. Choose a different archive.",
                    category.folder()
                ));
            }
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

/// Fallback notices for a resolved set. Categories the user chose (`user_chosen`) get none.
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
    let resolved = resolve_choices(context, &choices_of(config), false);
    apply_choices(config, owned, context, &resolved);
    let notices = fallbacks_for(context, &resolved, user_chosen);
    (resolved, notices)
}

/// Bundled resources (no custom archive): an explicit Next SEKAI default needs its bundled source
/// file. The file is named, and the source override is set when its slot is empty. Nothing else
/// is written, and no notice is produced. A missing bundled file is an error.
pub fn align_bundled_choices_with(
    config: &mut RenderConfig,
    owned: &mut BTreeSet<ResourceCategory>,
    bundle: &NextSekaiBundle,
) -> Result<()> {
    let choices = choices_of(config);
    for category in ResourceCategory::ALL {
        if choices.get(category) != Some(NEXT_SEKAI_DEFAULT_NAME) {
            continue;
        }
        next_sekai_name_in(bundle, category)?;
        let (Some(source), _) = bundle.source(category) else {
            bail!(
                "the bundled Next SEKAI file for {} is missing or unreadable",
                category.folder()
            );
        };
        if override_ref(&config.resource_overrides, category).is_none() {
            *override_mut(&mut config.resource_overrides, category) = Some(source.clone());
            owned.insert(category);
        }
    }
    Ok(())
}

/// Quick Render, preview and queue path with an explicit bundle: resolves the custom choices of
/// `config` in place and fails while any category is still unset. Bundled resources are left
/// untouched except for an explicit Next SEKAI default's source. Returns the notices.
pub fn finalize_custom_choices_with(
    config: &mut RenderConfig,
    owned: &mut BTreeSet<ResourceCategory>,
    bundle: &NextSekaiBundle,
) -> Result<Vec<String>> {
    if !needs_choices_with(config, bundle) {
        align_bundled_choices_with(config, owned, bundle)?;
        return Ok(Vec::new());
    }
    let context = choice_context_with(config, owned, bundle)?;
    let (resolved, notices) = resolve_in_place(config, owned, &context, &BTreeSet::new());
    let problems = choice_problems(&context.catalog, &resolved);
    if !problems.is_empty() {
        bail!("{}", problems.join(" "));
    }
    Ok(notices)
}

/// `finalize_custom_choices_with` using the active bundled files.
pub fn finalize_custom_choices(
    config: &mut RenderConfig,
    owned: &mut BTreeSet<ResourceCategory>,
) -> Result<Vec<String>> {
    finalize_custom_choices_with(config, owned, &NextSekaiBundle::active())
}

/// Headless (CLI) path with an explicit bundle. A name given explicitly must exist in the
/// archive, or it is an error. Categories with no name are resolved automatically, and each
/// automatic choice is returned as a notice for stderr. Any category that cannot be resolved is
/// an error that lists its items or the reason. Nothing is persisted.
pub fn finalize_headless_with(
    config: &mut RenderConfig,
    bundle: &NextSekaiBundle,
) -> Result<Vec<String>> {
    if !needs_choices_with(config, bundle) {
        let mut owned = BTreeSet::new();
        align_bundled_choices_with(config, &mut owned, bundle)?;
        return Ok(Vec::new());
    }
    let mut owned = BTreeSet::new();
    let context = choice_context_with(config, &owned, bundle)?;
    let explicit = choices_of(config);
    for category in ResourceCategory::ALL {
        if let Some(value) = explicit.get(category) {
            if !context.catalog.accepts(category, value) {
                let reason = context
                    .catalog
                    .next_sekai_unavailable
                    .get(&category)
                    .filter(|_| value == NEXT_SEKAI_DEFAULT_NAME)
                    .map(|reason| format!(": {reason}"))
                    .unwrap_or_default();
                bail!(
                    "{} \"{value}\" is not in the resource archive {}{reason}",
                    category.label(),
                    config.resources.display()
                );
            }
        }
    }
    let resolved = resolve_choices(&context, &explicit, true);
    let problems = choice_problems(&context.catalog, &resolved);
    if !problems.is_empty() {
        bail!("{}", problems.join(" "));
    }
    let user_chosen: BTreeSet<ResourceCategory> = ResourceCategory::ALL
        .into_iter()
        .filter(|category| explicit.get(*category).is_some())
        .collect();
    let notices = fallbacks_for(&context, &resolved, &user_chosen);
    apply_choices(config, &mut owned, &context, &resolved);
    Ok(notices)
}

/// `finalize_headless_with` using the active bundled files.
pub fn finalize_headless(config: &mut RenderConfig) -> Result<Vec<String>> {
    finalize_headless_with(config, &NextSekaiBundle::active())
}

/// For callers that read the name fields directly (the realtime preview worker): replaces each
/// Next SEKAI default name with the bundled item name it stands for, and sets the bundled source
/// where the slot is empty. Other names are left as they are. Errors when a bundled file is missing.
pub fn expand_next_sekai_names_with(
    config: &mut RenderConfig,
    bundle: &NextSekaiBundle,
) -> Result<()> {
    let mut owned = BTreeSet::new();
    align_bundled_choices_with(config, &mut owned, bundle)?;
    let mut choices = choices_of(config);
    for category in ResourceCategory::ALL {
        if choices.get(category) == Some(NEXT_SEKAI_DEFAULT_NAME) {
            choices.set(category, Some(next_sekai_name_in(bundle, category)?));
        }
    }
    write_choices(config, &choices);
    Ok(())
}

/// The item name each category loads with `choices` applied: an explicit name, the bundled Next
/// SEKAI name, or the selected engine's default when the choice is absent. None loads nothing, so
/// its category is left out. Used by compatibility analysis to report what the render uses.
pub fn names_in_use_with(
    mut defaults: BTreeMap<String, String>,
    choices: &ResourceChoices,
    bundle: &NextSekaiBundle,
) -> Result<BTreeMap<String, String>> {
    for category in ResourceCategory::ALL {
        match choices.get(category) {
            None => {}
            Some(NONE_NAME) => {
                defaults.remove(category.folder());
            }
            Some(NEXT_SEKAI_DEFAULT_NAME) => {
                let name = next_sekai_name_in(bundle, category)?;
                defaults.insert(category.folder().to_owned(), name);
            }
            Some(name) => {
                defaults.insert(category.folder().to_owned(), name.to_owned());
            }
        }
    }
    Ok(defaults)
}

/// Expands a single optional name: the Next SEKAI default becomes its bundled item name, and any
/// other name (including none) is returned unchanged.
pub fn expand_next_sekai_name_choice(
    name: Option<String>,
    category: ResourceCategory,
) -> Result<Option<String>> {
    match name.as_deref() {
        Some(NEXT_SEKAI_DEFAULT_NAME) => Ok(Some(next_sekai_name(category)?)),
        _ => Ok(name),
    }
}

/// The choices the render resolves with no picker (CLI and compatibility): the automatic rules
/// applied to a copy of the configuration. On an error the names are left to the engine defaults.
pub fn automatic_choices(
    engine: &Path,
    resources: &Path,
    skin_source: Option<&Path>,
) -> ResourceChoices {
    let mut config = RenderConfig {
        engine: engine.to_path_buf(),
        resources: resources.to_path_buf(),
        ..RenderConfig::default()
    };
    config.resource_overrides.skin = skin_source.map(Path::to_path_buf);
    match finalize_headless(&mut config) {
        Ok(_) => choices_of(&config),
        Err(_) => ResourceChoices::default(),
    }
}

/// Bundled archive each category defaulted to Next SEKAI loads from, keyed by category folder.
pub fn next_sekai_archives_with(
    choices: &ResourceChoices,
    bundle: &NextSekaiBundle,
) -> BTreeMap<String, PathBuf> {
    let mut archives = BTreeMap::new();
    for category in ResourceCategory::ALL {
        if choices.get(category) == Some(NEXT_SEKAI_DEFAULT_NAME) {
            if let (Some(source), _) = bundle.source(category) {
                archives.insert(category.folder().to_owned(), source.clone());
            }
        }
    }
    archives
}

/// `expand_next_sekai_names_with` using the active bundled files.
pub fn expand_next_sekai_names(config: &mut RenderConfig) -> Result<()> {
    expand_next_sekai_names_with(config, &NextSekaiBundle::active())
}

#[cfg(test)]
#[path = "resource_selection/tests.rs"]
mod tests;
