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

#[test]
fn catalog_lists_items_per_category_and_skips_index_and_nested_entries() {
    let catalog = catalog_from_entry_names(custom_names());
    assert_eq!(catalog.skins, vec!["my-skin-a", "my-skin-b"]);
    assert_eq!(catalog.backgrounds, vec!["my-bg-one"]);
    assert_eq!(catalog.effects, vec!["my-fx", "my-fx-2"]);
    assert_eq!(catalog.particles, vec!["my-particles"]);
}

#[test]
fn single_item_is_preselected_when_engine_default_is_absent() {
    let catalog = catalog_from_entry_names(custom_names());
    let engine = defaults(&[("backgrounds", "coconut-next-sekai-1")]);
    let resolved = resolve_choices(&catalog, &engine, &ResourceChoices::default());
    assert_eq!(resolved.background.as_deref(), Some("my-bg-one"));
    assert_eq!(resolved.particle.as_deref(), Some("my-particles"));
    // Several items and no default: the user has to choose.
    assert_eq!(resolved.effect, None);
    assert_eq!(resolved.skin, None);
}

#[test]
fn engine_default_is_used_when_present_in_archive() {
    let catalog = catalog_from_entry_names(custom_names());
    let engine = defaults(&[("effects", "my-fx-2"), ("skins", "my-skin-b")]);
    let resolved = resolve_choices(&catalog, &engine, &ResourceChoices::default());
    assert_eq!(resolved.effect.as_deref(), Some("my-fx-2"));
    assert_eq!(resolved.skin.as_deref(), Some("my-skin-b"));
}

#[test]
fn valid_previous_choice_beats_engine_default_and_invalid_one_is_replaced() {
    let catalog = catalog_from_entry_names(custom_names());
    let engine = defaults(&[("skins", "my-skin-b")]);
    let previous = ResourceChoices {
        skin: Some("my-skin-a".into()),
        effect: Some("gone-fx".into()),
        ..ResourceChoices::default()
    };
    let resolved = resolve_choices(&catalog, &engine, &previous);
    assert_eq!(resolved.skin.as_deref(), Some("my-skin-a"));
    assert_eq!(resolved.effect, None);
}

#[test]
fn none_is_kept_for_optional_categories_only() {
    let catalog = catalog_from_entry_names(custom_names());
    let previous = ResourceChoices {
        background: Some(NONE_NAME.into()),
        skin: Some(NONE_NAME.into()),
        ..ResourceChoices::default()
    };
    let resolved = resolve_choices(&catalog, &BTreeMap::new(), &previous);
    assert_eq!(resolved.background.as_deref(), Some(NONE_NAME));
    assert_eq!(resolved.skin, None, "the skin never accepts None");
}

#[test]
fn optional_category_with_no_items_resolves_to_none_and_skin_stays_unset() {
    let catalog = catalog_from_entry_names(["sonolus/skins/only-skin"]);
    let resolved = resolve_choices(&catalog, &BTreeMap::new(), &ResourceChoices::default());
    assert_eq!(resolved.background.as_deref(), Some(NONE_NAME));
    assert_eq!(resolved.effect.as_deref(), Some(NONE_NAME));
    assert_eq!(resolved.particle.as_deref(), Some(NONE_NAME));
    assert_eq!(resolved.skin.as_deref(), Some("only-skin"));
}

#[test]
fn unset_categories_are_reported_by_name() {
    let catalog = catalog_from_entry_names(custom_names());
    let resolved = resolve_choices(&catalog, &BTreeMap::new(), &ResourceChoices::default());
    let problems = choice_problems(&catalog, &resolved);
    assert_eq!(
        problems,
        vec![
            "Choose a skin from the resource archive.".to_owned(),
            "Choose effects from the resource archive, or None.".to_owned(),
        ]
    );
}

#[test]
fn archive_without_skins_reports_that_it_has_none() {
    let catalog = catalog_from_entry_names(["sonolus/backgrounds/bg"]);
    let problems = choice_problems(&catalog, &ResourceChoices::default());
    assert!(problems
        .iter()
        .any(|p| p == "The resource archive has no skins. Choose a different archive."));
}

#[test]
fn synthetic_archive_on_disk_drives_the_full_choice_flow() {
    let dir = TempDir::new("archive");
    let resources = write_zip(&dir.0, "custom.scp", &custom_names());
    let engine = write_zip(&dir.0, "engine.zip", &["engine.json"]);
    let catalog = read_catalog(&resources).expect("read synthetic archive");
    assert_eq!(catalog.skins, vec!["my-skin-a", "my-skin-b"]);

    // Per-category override files supply their own item lists.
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

    // An engine without metadata has no defaults, so single items resolve and the rest wait.
    assert!(engine_defaults(&engine).expect("defaults").is_empty());
}

#[test]
fn finalize_fills_choices_for_custom_archive_and_blocks_while_unset() {
    let dir = TempDir::new("finalize");
    let resources = write_zip(&dir.0, "custom.scp", &custom_names());
    let mut config = RenderConfig {
        resources: resources.clone(),
        ..RenderConfig::default()
    };
    // Two skins and two effects with no engine defaults: the skin is unset, so it blocks.
    let error = finalize_custom_choices(&mut config).expect_err("skin must be chosen");
    assert!(error.to_string().contains("Choose a skin"), "{error}");
    assert!(error.to_string().contains("effects"), "{error}");
    assert_eq!(
        config.resource_overrides.background_name.as_deref(),
        Some("my-bg-one")
    );

    // Once the user picks a skin and an effect, the same config passes.
    config.skin = Some("my-skin-b".into());
    config.resource_overrides.effect_name = Some("my-fx".into());
    finalize_custom_choices(&mut config).expect("complete custom selection");
    assert_eq!(config.skin.as_deref(), Some("my-skin-b"));
    assert_eq!(
        config.resource_overrides.effect_name.as_deref(),
        Some("my-fx")
    );
}

#[test]
fn bundled_resources_are_left_untouched() {
    let mut config = RenderConfig::default();
    config.resource_overrides.particle_name = Some("engine-default-name".into());
    finalize_custom_choices(&mut config).expect("bundled resources need no choices");
    assert_eq!(
        config.resource_overrides.particle_name.as_deref(),
        Some("engine-default-name")
    );
    assert_eq!(config.skin, None);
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
