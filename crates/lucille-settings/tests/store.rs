use lucille_settings::{Error, Settings, Store, field};
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Motion {
    System,
    On,
    Off,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Prefs {
    size: u8,
    motion: Motion,
    enabled: bool,
    path: Option<std::path::PathBuf>,
}

impl Settings for Prefs {
    const DEFAULTS: &str =
        "# Size in pixels\nsize: 14\n\n# Movement\nmotion: system\nenabled: true\npath: null\n";
    fn validate(&self) -> Result<(), String> {
        (11..=20)
            .contains(&self.size)
            .then_some(())
            .ok_or("size out of range".into())
    }
}

#[test]
fn template_is_the_only_source_of_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config/settings.yaml");
    let mut store = Store::<Prefs>::open(&path).unwrap();
    assert_eq!(store.problem(), None);
    let initial = fs::read_to_string(&path).unwrap();
    assert!(initial.ends_with("# Size in pixels\n# size: 14\n\n# Movement\n# motion: system\n# enabled: true\n# path: null\n"));
    let size = field!(Prefs, size);
    store.update(|s| size.set(s, 18)).unwrap();
    assert!(store.modified(size));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        initial.replace("# size: 14", "size: 18")
    );
    store.reset_field(size).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), initial);
}

#[test]
fn migrate_partial_files_and_merge_external_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.yaml");
    fs::write(&path, "size: 14\nmotion: on\n").unwrap();
    let mut store = Store::<Prefs>::open(&path).unwrap();
    assert_eq!(store.problem(), None);
    assert_eq!(store.get().motion, Motion::On);
    assert!(fs::read_to_string(&path).unwrap().contains("# size: 14"));
    fs::write(&path, "motion: off\nenabled: false\n").unwrap();
    store.update(|s| s.size += 1).unwrap();
    assert_eq!(store.get().motion, Motion::Off);
    assert!(!store.get().enabled);
    assert_eq!(store.get().size, 15);
    store.reset().unwrap();
    assert_eq!(store.get(), store.defaults());
}

#[test]
fn invalid_inputs_never_get_normalized_away() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.yaml");
    for broken in [
        "size: 21",
        "enabled: on",
        "null",
        "[]",
        "motion: invalid",
        "size: null",
        "size: 14\nsize: 15",
        "size: [",
        "motion: maybe",
        "size: [14]",
        "enabled: 1",
        "unknown: true",
        "size: 16\n---\nsize: 17",
    ] {
        fs::write(&path, broken).unwrap();
        let mut store = Store::<Prefs>::open(&path).unwrap();
        assert!(store.problem().is_some(), "{broken}");
        assert!(store.reset().is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
    }
}

#[test]
fn reload_and_recovery_preserve_last_good_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.yaml");
    let mut store = Store::<Prefs>::open(&path).unwrap();
    fs::write(&path, "size: 18").unwrap();
    store.reload().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "size: 18");
    assert!(store.update(|s| s.size = 50).is_err());
    assert_eq!(store.get().size, 18);
    fs::write(&path, "size: [").unwrap();
    assert!(store.reload().is_err());
    assert_eq!(store.get().size, 18);
    fs::write(&path, "# inherit").unwrap();
    store.reload().unwrap();
    assert_eq!(store.problem(), None);
    assert_eq!(store.get().size, 14);
}

#[test]
fn paths_are_scalars_even_with_yaml_punctuation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.yaml");
    let mut store = Store::<Prefs>::open(&path).unwrap();
    for file in [
        "logo: #1.wasm",
        "한글/abc.wasm",
        "true",
        "null",
        "a\nb",
        "a\\b",
    ] {
        store.update(|s| s.path = Some(file.into())).unwrap();
        store.reload().unwrap();
        assert_eq!(store.get().path, Some(file.into()));
    }
}

#[test]
fn incomplete_defaults_are_a_schema_error() {
    #[derive(Clone, PartialEq, Serialize, Deserialize)]
    struct Bad {
        size: u8,
        missing: bool,
    }
    impl Settings for Bad {
        const DEFAULTS: &str = "size: 14";
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken");
    assert!(matches!(Store::<Bad>::open(&path), Err(Error::Schema(_))));
    assert!(!path.exists());
}

#[cfg(unix)]
#[test]
fn symlink_survives_atomic_replace_and_dangling_links_are_blocked() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.yaml");
    let target = dir.path().join("dotfile");
    std::os::unix::fs::symlink(&target, &path).unwrap();
    let mut store = Store::<Prefs>::open(&path).unwrap();
    assert!(store.update(|s| s.size = 20).is_err());
    assert!(!target.exists());
    fs::write(&target, "size: 18").unwrap();
    store.update(|s| s.size += 1).unwrap();
    assert!(path.is_symlink());
    assert!(fs::read_to_string(&target).unwrap().contains("size: 19"));
}

#[test]
fn upgrades_change_inherited_values_and_keep_overrides() {
    #[derive(Clone, PartialEq, Serialize, Deserialize)]
    struct V1 {
        size: u8,
        compact: bool,
    }
    impl Settings for V1 {
        const DEFAULTS: &str = "size: 14\ncompact: false\n";
    }

    #[derive(Clone, PartialEq, Serialize, Deserialize)]
    struct V2 {
        size: u8,
        compact: bool,
        hints: bool,
    }
    impl Settings for V2 {
        const DEFAULTS: &str = "size: 16\ncompact: false\nhints: true\n";
    }

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.yaml");
    Store::<V1>::open(&path)
        .unwrap()
        .update(|s| s.compact = true)
        .unwrap();
    let store = Store::<V2>::open(&path).unwrap();
    assert_eq!(store.get().size, 16);
    assert!(store.get().compact && store.get().hints);
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .ends_with("# size: 16\ncompact: true\n# hints: true\n")
    );
}

#[test]
fn runtime_only_changes_cannot_silently_succeed() {
    #[derive(Clone, PartialEq, Serialize, Deserialize)]
    struct Bad {
        enabled: bool,
        #[serde(skip)]
        last_checked: Option<u64>,
    }
    impl Settings for Bad {
        const DEFAULTS: &str = "enabled: true\n";
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.yaml");
    let mut store = Store::<Bad>::open(&path).unwrap();
    let before = fs::read_to_string(&path).unwrap();
    assert!(store.update(|s| s.last_checked = Some(42)).is_err());
    assert_eq!(store.get().last_checked, None);
    assert_eq!(fs::read_to_string(path).unwrap(), before);
}
