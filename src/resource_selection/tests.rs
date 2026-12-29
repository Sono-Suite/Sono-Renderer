use super::*;
use std::io::Write;

/// Removes its directory on drop, so failed assertions still clean up.
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let unique = format!(
            "sono-resource-selection-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        );
        let path = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&path).expect("create test directory");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes a ZIP whose entries are `names` (empty bodies) and returns its path.
fn write_zip(dir: &Path, file: &str, names: &[&str]) -> PathBuf {
    let path = dir.join(file);
    let mut writer = zip::ZipWriter::new(File::create(&path).expect("create zip"));
    let options = zip::write::SimpleFileOptions::default();
    for name in names {
        writer.start_file(*name, options).expect("start entry");
        writer.write_all(b"{}").expect("write entry");
    }
    writer.finish().expect("finish zip");
    path
}

fn defaults(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(folder, name)| ((*folder).to_owned(), (*name).to_owned()))
        .collect()
}

/// Synthetic archive: names deliberately differ from the Next SEKAI engine defaults.
fn custom_names() -> Vec<&'static str> {
    vec![
        "sonolus/skins/my-skin-b",
        "sonolus/skins/my-skin-a",
        "sonolus/skins/list",
        "sonolus/skins/my-skin-a/nested/file.png",
        "sonolus/backgrounds/my-bg-one",
        "sonolus/backgrounds/info",
        "sonolus/effects/my-fx",
        "sonolus/effects/my-fx-2",
        "sonolus/particles/my-particles",
        "sonolus/unknown/ignored",
        "other/skins/ignored",
    ]
}

/// Context built from explicit inputs, so tests never depend on the installed Next SEKAI files.
fn context(
    resources: &Path,
    overrides: &ResourceOverrides,
    engine_defaults: BTreeMap<String, String>,
    sources: &BTreeMap<ResourceCategory, PathBuf>,
) -> ChoiceContext {
    build_choice_context(
        resources,
        overrides,
        &BTreeSet::new(),
        engine_defaults,
        sources,
    )
    .expect("build context")
}

#[test]
fn catalog_lists_items_per_category_and_skips_index_and_nested_entries() {
    let catalog = catalog_from_entry_names(custom_names());
    assert_eq!(catalog.skins, vec!["my-skin-a", "my-skin-b"]);
    assert_eq!(catalog.backgrounds, vec!["my-bg-one"]);
    assert_eq!(catalog.effects, vec!["my-fx", "my-fx-2"]);
    assert_eq!(catalog.particles, vec!["my-particles"]);
}

#[test]
fn single_item_is_preselected_and_reported_when_engine_default_is_absent() {
    let dir = TempDir::new("single");
    let resources = write_zip(&dir.0, "custom.scp", &custom_names());
    let ctx = context(
        &resources,
        &ResourceOverrides::default(),
        defaults(&[("backgrounds", "coconut-next-sekai-1")]),
        &BTreeMap::new(),
    );
    let resolved = resolve_choices(&ctx, &ResourceChoices::default());
    assert_eq!(resolved.background.as_deref(), Some("my-bg-one"));
    assert_eq!(resolved.particle.as_deref(), Some("my-particles"));
    assert_eq!(
        resolved.effect, None,
        "several effects and no default: the user chooses"
    );
    let notice = describe_fallback(&ctx, ResourceCategory::Background, "my-bg-one")
        .expect("a substituted item is a fallback");
    assert!(
        notice.contains("Background") && notice.contains("my-bg-one"),
        "{notice}"
    );
    assert!(notice.contains("coconut-next-sekai-1"), "{notice}");
}

#[test]
fn engine_default_present_in_archive_is_used_without_a_notice() {
    let dir = TempDir::new("default");
    let resources = write_zip(&dir.0, "custom.scp", &custom_names());
    let ctx = context(
        &resources,
        &ResourceOverrides::default(),
        defaults(&[("effects", "my-fx-2"), ("skins", "my-skin-b")]),
        &BTreeMap::new(),
    );
    let resolved = resolve_choices(&ctx, &ResourceChoices::default());
    assert_eq!(resolved.effect.as_deref(), Some("my-fx-2"));
    assert_eq!(resolved.skin.as_deref(), Some("my-skin-b"));
    assert_eq!(
        describe_fallback(&ctx, ResourceCategory::Effect, "my-fx-2"),
        None
    );
    assert_eq!(
        describe_fallback(&ctx, ResourceCategory::Skin, "my-skin-b"),
        None
    );
}

#[test]
fn valid_previous_choice_beats_engine_default_and_invalid_one_is_replaced() {
    let dir = TempDir::new("previous");
    let resources = write_zip(&dir.0, "custom.scp", &custom_names());
    let ctx = context(
        &resources,
        &ResourceOverrides::default(),
        defaults(&[("skins", "my-skin-b")]),
        &BTreeMap::new(),
    );
    let previous = ResourceChoices {
        skin: Some("my-skin-a".into()),
        effect: Some("gone-fx".into()),
        ..ResourceChoices::default()
    };
    let resolved = resolve_choices(&ctx, &previous);
    assert_eq!(resolved.skin.as_deref(), Some("my-skin-a"));
    assert_eq!(resolved.effect, None);
}

#[test]
fn none_is_kept_for_optional_categories_only() {
    let dir = TempDir::new("none");
    let resources = write_zip(&dir.0, "custom.scp", &custom_names());
    let ctx = context(
        &resources,
        &ResourceOverrides::default(),
        BTreeMap::new(),
        &BTreeMap::new(),
    );
    let previous = ResourceChoices {
        background: Some(NONE_NAME.into()),
        skin: Some(NONE_NAME.into()),
        ..ResourceChoices::default()
    };
    let resolved = resolve_choices(&ctx, &previous);
    assert_eq!(resolved.background.as_deref(), Some(NONE_NAME));
    assert_eq!(
        resolved.skin, None,
        "the skin never accepts None, and two skins need a choice"
    );
    assert!(!ctx.catalog.accepts(ResourceCategory::Skin, NONE_NAME));
}

#[test]
fn empty_optional_category_with_no_bundled_default_becomes_none_and_is_reported() {
    let dir = TempDir::new("empty-optional");
    let resources = write_zip(&dir.0, "custom.scp", &["sonolus/skins/only-skin"]);
    let ctx = context(
        &resources,
        &ResourceOverrides::default(),
        BTreeMap::new(),
        &BTreeMap::new(),
    );
    let resolved = resolve_choices(&ctx, &ResourceChoices::default());
    assert_eq!(resolved.background.as_deref(), Some(NONE_NAME));
    assert_eq!(resolved.skin.as_deref(), Some("only-skin"));
    let notice = describe_fallback(&ctx, ResourceCategory::Background, NONE_NAME)
        .expect("None is a fallback here");
    assert!(notice.contains("None"), "{notice}");
}

#[test]
fn archive_without_skins_uses_bundled_next_sekai_skin_when_offered() {
    let dir = TempDir::new("skin-fallback");
    let resources = write_zip(&dir.0, "custom.scp", &["sonolus/backgrounds/bg"]);
    let skin_archive = write_zip(
        &dir.0,
        "nse-skin.scp",
        &["sonolus/skins/coconut-next-sekai-1"],
    );
    let sources = BTreeMap::from([(ResourceCategory::Skin, skin_archive.clone())]);
    let ctx = context(
        &resources,
        &ResourceOverrides::default(),
        defaults(&[("skins", "coconut-next-sekai-1")]),
        &sources,
    );
    assert!(ctx.catalog.next_sekai.contains(&ResourceCategory::Skin));
    let resolved = resolve_choices(&ctx, &ResourceChoices::default());
    assert_eq!(resolved.skin.as_deref(), Some(NEXT_SEKAI_DEFAULT_NAME));
    let notice =
        describe_fallback(&ctx, ResourceCategory::Skin, NEXT_SEKAI_DEFAULT_NAME).expect("notice");
    assert!(
        notice.contains("Skin") && notice.contains("Next SEKAI default"),
        "{notice}"
    );
}

#[test]
fn next_sekai_default_is_offered_only_when_bundled_archive_holds_the_engine_default() {
    let dir = TempDir::new("offer");
    let resources = write_zip(&dir.0, "custom.scp", &["sonolus/skins/my-skin"]);
    let defaults_archive = write_zip(
        &dir.0,
        "nse-defaults.scp",
        &["sonolus/backgrounds/engine-bg"],
    );
    let sources: BTreeMap<_, _> = [ResourceCategory::Background, ResourceCategory::Particle]
        .into_iter()
        .map(|c| (c, defaults_archive.clone()))
        .collect();

    // Offered: the bundled archive holds the engine default name.
    let offered = context(
        &resources,
        &ResourceOverrides::default(),
        defaults(&[("backgrounds", "engine-bg")]),
        &sources,
    );
    assert_eq!(
        offered.catalog.next_sekai,
        vec![ResourceCategory::Background]
    );
    assert!(offered
        .next_sekai_sources
        .contains_key(&ResourceCategory::Background));
    assert_eq!(
        resolve_choices(&offered, &ResourceChoices::default())
            .background
            .as_deref(),
        Some(NEXT_SEKAI_DEFAULT_NAME)
    );

    // Not offered: the bundled archive lacks the engine default name.
    let missing = context(
        &resources,
        &ResourceOverrides::default(),
        defaults(&[("backgrounds", "other")]),
        &sources,
    );
    assert!(missing.catalog.next_sekai.is_empty());

    // Not offered: the user already has a source override for that category.
    let overridden = ResourceOverrides {
        background: Some(write_zip(
            &dir.0,
            "user-bg.scp",
            &["sonolus/backgrounds/user"],
        )),
        ..ResourceOverrides::default()
    };
    let user = context(
        &resources,
        &overridden,
        defaults(&[("backgrounds", "engine-bg")]),
        &sources,
    );
    assert!(!user
        .catalog
        .next_sekai
        .contains(&ResourceCategory::Background));
}

#[test]
fn unset_categories_are_listed_by_name() {
    let dir = TempDir::new("problems");
    let resources = write_zip(&dir.0, "custom.scp", &custom_names());
    let ctx = context(
        &resources,
        &ResourceOverrides::default(),
        BTreeMap::new(),
        &BTreeMap::new(),
    );
    let resolved = resolve_choices(&ctx, &ResourceChoices::default());
    let problems = choice_problems(&ctx.catalog, &resolved);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(
        problems[0].contains("skin") && problems[0].contains("my-skin-a, my-skin-b"),
        "{problems:?}"
    );
    assert!(
        problems[1].contains("effects") && problems[1].contains("my-fx, my-fx-2"),
        "{problems:?}"
    );
}

#[test]
fn archive_without_any_skin_or_default_reports_that_it_has_none() {
    let problems = choice_problems(
        &catalog_from_entry_names(["sonolus/backgrounds/bg"]),
        &ResourceChoices::default(),
    );
    assert!(problems
        .iter()
        .any(|p| p == "The resource archive has no skins. Choose a different archive."));
}

#[test]
fn per_category_override_file_supplies_its_own_items() {
    let dir = TempDir::new("override");
    let resources = write_zip(&dir.0, "custom.scp", &custom_names());
    let particle_file = write_zip(
        &dir.0,
        "particles.scp",
        &["sonolus/particles/other-particles"],
    );
    let overrides = ResourceOverrides {
        particles: Some(particle_file.clone()),
        ..ResourceOverrides::default()
    };
    let combined = catalog_for_config(&resources, &overrides).expect("combined catalog");
    assert_eq!(combined.particles, vec!["other-particles"]);
    assert_eq!(combined.backgrounds, vec!["my-bg-one"]);
    assert_eq!(
        category_archive(ResourceCategory::Particle, &resources, &overrides),
        particle_file.as_path()
    );
}

#[test]
fn apply_sets_and_clears_only_the_sources_the_picker_owns() {
    let dir = TempDir::new("apply");
    let resources = write_zip(&dir.0, "custom.scp", &["sonolus/skins/my-skin"]);
    let defaults_archive = write_zip(
        &dir.0,
        "nse-defaults.scp",
        &["sonolus/backgrounds/engine-bg"],
    );
    let user_effects = write_zip(&dir.0, "user-fx.scp", &["sonolus/effects/user-fx"]);
    let sources = BTreeMap::from([(ResourceCategory::Background, defaults_archive.clone())]);
    let mut config = RenderConfig {
        resources: resources.clone(),
        ..RenderConfig::default()
    };
    config.resource_overrides.effects = Some(user_effects.clone());
    let mut owned = BTreeSet::new();
    let ctx = context(
        &resources,
        &config.resource_overrides,
        defaults(&[("backgrounds", "engine-bg")]),
        &sources,
    );
    let resolved = resolve_choices(&ctx, &choices_of(&config));
    apply_choices(&mut config, &mut owned, &ctx, &resolved);
    assert_eq!(
        config.resource_overrides.background.as_deref(),
        Some(defaults_archive.as_path())
    );
    assert!(owned.contains(&ResourceCategory::Background));
    assert_eq!(
        config.resource_overrides.background_name.as_deref(),
        Some(NEXT_SEKAI_DEFAULT_NAME)
    );

    // Switching to an item of the custom archive clears the picker's source, and only that.
    config.resource_overrides.background_name = None;
    let picked = ResourceChoices {
        background: Some("my-bg".into()),
        ..resolved.clone()
    };
    let items_ctx = ChoiceContext {
        catalog: catalog_from_entry_names(["sonolus/backgrounds/my-bg"]),
        defaults: BTreeMap::new(),
        next_sekai_sources: BTreeMap::new(),
    };
    apply_choices(&mut config, &mut owned, &items_ctx, &picked);
    assert_eq!(config.resource_overrides.background, None);
    assert!(owned.is_empty());
    assert_eq!(
        config.resource_overrides.effects.as_deref(),
        Some(user_effects.as_path()),
        "user source kept"
    );

    // A user-set source is never cleared by release.
    config.resource_overrides.background = Some(defaults_archive.clone());
    release_next_sekai_sources(&mut config, &mut owned);
    assert_eq!(
        config.resource_overrides.background.as_deref(),
        Some(defaults_archive.as_path())
    );
}

#[test]
fn release_clears_picker_sources_when_the_archive_goes_away() {
    let mut config = RenderConfig::default();
    config.resource_overrides.skin = Some(PathBuf::from("nse-skin.scp"));
    config.resource_overrides.particles = Some(PathBuf::from("user-particles.scp"));
    let mut owned = BTreeSet::from([ResourceCategory::Skin]);
    release_next_sekai_sources(&mut config, &mut owned);
    assert_eq!(config.resource_overrides.skin, None);
    assert_eq!(
        config.resource_overrides.particles,
        Some(PathBuf::from("user-particles.scp"))
    );
}

#[test]
fn quick_path_blocks_while_unset_and_reports_fallbacks() {
    let dir = TempDir::new("finalize");
    let resources = write_zip(&dir.0, "custom.scp", &custom_names());
    let mut config = RenderConfig {
        resources: resources.clone(),
        ..RenderConfig::default()
    };
    let mut owned = BTreeSet::new();
    // Two skins and two effects with no engine defaults: the skin and effects are unset.
    let error = finalize_custom_choices(&mut config, &mut owned).expect_err("skin must be chosen");
    assert!(error.to_string().contains("skin"), "{error}");
    assert!(error.to_string().contains("my-fx"), "{error}");
    assert_eq!(
        config.resource_overrides.background_name.as_deref(),
        Some("my-bg-one")
    );

    config.skin = Some("my-skin-b".into());
    config.resource_overrides.effect_name = Some("my-fx".into());
    let notices =
        finalize_custom_choices(&mut config, &mut owned).expect("complete custom selection");
    assert_eq!(config.skin.as_deref(), Some("my-skin-b"));
    assert!(
        notices.iter().any(|n| n.contains("Background")),
        "{notices:?}"
    );
}

#[test]
fn headless_explicit_missing_name_is_an_error_and_auto_names_are_reported() {
    let dir = TempDir::new("headless");
    let resources = write_zip(&dir.0, "custom.scp", &custom_names());

    let mut missing = RenderConfig {
        resources: resources.clone(),
        skin: Some("my-skin-a".into()),
        ..RenderConfig::default()
    };
    missing.resource_overrides.particle_name = Some("not-in-archive".into());
    let error = finalize_headless(&mut missing).expect_err("explicit missing name stays an error");
    assert!(error.to_string().contains("not-in-archive"), "{error}");

    let mut auto = RenderConfig {
        resources: resources.clone(),
        skin: Some("my-skin-a".into()),
        ..RenderConfig::default()
    };
    auto.resource_overrides.effect_name = Some("my-fx".into());
    let notices = finalize_headless(&mut auto).expect("auto names resolve");
    // Background and particles are single items with no engine default to match: reported.
    assert!(
        notices.iter().any(|n| n.starts_with("Background:")),
        "{notices:?}"
    );
    assert!(
        notices.iter().any(|n| n.starts_with("Particles:")),
        "{notices:?}"
    );
    // The explicit effect is the user's own choice, so it is not reported.
    assert!(
        !notices.iter().any(|n| n.starts_with("Effects:")),
        "{notices:?}"
    );
    assert_eq!(
        auto.resource_overrides.background_name.as_deref(),
        Some("my-bg-one")
    );
}

#[test]
fn headless_unresolved_category_lists_the_archive_items() {
    let dir = TempDir::new("headless-unresolved");
    let resources = write_zip(&dir.0, "custom.scp", &custom_names());
    let mut config = RenderConfig {
        resources,
        ..RenderConfig::default()
    };
    let error = finalize_headless(&mut config).expect_err("skin is ambiguous");
    assert!(
        error.to_string().contains("my-skin-a, my-skin-b"),
        "{error}"
    );
}

#[test]
fn bundled_resources_are_left_untouched() {
    let mut config = RenderConfig::default();
    config.resource_overrides.particle_name = Some("engine-default-name".into());
    let mut owned = BTreeSet::new();
    let notices = finalize_custom_choices(&mut config, &mut owned)
        .expect("bundled resources need no choices");
    assert!(notices.is_empty());
    assert_eq!(
        config.resource_overrides.particle_name.as_deref(),
        Some("engine-default-name")
    );
    assert_eq!(config.skin, None);
    let headless = finalize_headless(&mut config).expect("bundled headless is a no-op");
    assert!(headless.is_empty());
}

#[test]
fn clear_choices_removes_picker_names() {
    let mut config = RenderConfig::default();
    config.skin = Some("x".into());
    config.resource_overrides.background_name = Some(NONE_NAME.into());
    clear_choices(&mut config);
    assert_eq!(config.skin, None);
    assert_eq!(config.resource_overrides.background_name, None);
}

#[test]
fn saved_override_serialization_is_unchanged_without_a_skin_source() {
    let value = serde_json::to_value(ResourceOverrides::default()).expect("serialize");
    assert!(
        value.get("skin").is_none(),
        "absent skin source must not appear in saved projects"
    );
    let parsed: ResourceOverrides =
        serde_json::from_value(serde_json::json!({})).expect("old projects parse");
    assert_eq!(parsed, ResourceOverrides::default());
}

#[test]
fn engine_defaults_are_read_from_a_single_top_level_folder_engine() {
    let dir = TempDir::new("engine-prefix");
    let engine = dir.0.join("engine.zip");
    let mut writer = zip::ZipWriter::new(File::create(&engine).expect("create engine zip"));
    let options = zip::write::SimpleFileOptions::default();
    writer
        .start_file("Next RUSH/engine.json", options)
        .expect("start");
    writer
        .write_all(br#"{"skin_name":"synthetic-skin","background_name":"synthetic-bg"}"#)
        .expect("write");
    writer.finish().expect("finish");
    let defaults = engine_defaults(&engine).expect("read defaults");
    assert_eq!(
        defaults.get("skins").map(String::as_str),
        Some("synthetic-skin")
    );
    assert_eq!(
        defaults.get("backgrounds").map(String::as_str),
        Some("synthetic-bg")
    );
}
