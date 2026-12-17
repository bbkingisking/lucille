use lucille_settings::{Error, SettingChoice, Settings, Store};
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, SettingChoice)]
#[serde(rename_all = "lowercase")]
enum Motion {
    /// Follow the desktop.
    #[choice(label = "System default")]
    System,
    /// Always reduce.
    On,
    /// Always animate.
    Off,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Settings)]
struct Prefs {
    /// Size in pixels
    #[setting(default = 14, range = 11..=20)]
    size: u8,
    /// Movement
    #[setting(default = Motion::System)]
    motion: Motion,
    #[setting(default = true)]
    enabled: bool,
    #[setting(default = None)]
    path: Option<std::path::PathBuf>,
}

#[test]
fn export_is_stable_and_uses_serde_names_in_declaration_order() {
    let yaml = Prefs::defaults_yaml().unwrap();
    assert_eq!(
        yaml,
        "# Size in pixels\n# Range: 11–20\nsize: 14\n\n# Movement\n#   system: Follow the desktop.\n#   on: Always reduce.\n#   off: Always animate.\nmotion: system\n\nenabled: true\n\npath: null\n"
    );
    assert_eq!(yaml, Prefs::defaults_yaml().unwrap());
    assert_eq!(Motion::CHOICES[0].label, "System default");
    assert_eq!(Prefs::SIZE.bounds, Some((11, 20)));
}

#[test]
fn generated_defaults_are_commented_out_in_the_user_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config/settings.yaml");
    let mut store = Store::<Prefs>::open(&path).unwrap();
    assert_eq!(store.problem(), None);
    let initial = fs::read_to_string(&path).unwrap();
    assert!(initial.lines().all(|l| l.is_empty() || l.starts_with('#')));
    for line in Prefs::defaults_yaml()
        .unwrap()
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        assert!(initial.contains(&format!("# {line}\n")));
    }
    let size = Prefs::SIZE;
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
fn out_of_range_defaults_are_a_schema_error() {
    #[derive(Clone, PartialEq, Serialize, Deserialize, Settings)]
    struct Bad {
        #[setting(default = 9, range = 11..=20)]
        size: u8,
    }
    assert!(matches!(Bad::defaults_yaml(), Err(Error::Schema(_))));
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
    #[derive(Clone, PartialEq, Serialize, Deserialize, Settings)]
    struct V1 {
        #[setting(default = 14)]
        size: u8,
        #[setting(default = false)]
        compact: bool,
    }
    #[derive(Clone, PartialEq, Serialize, Deserialize, Settings)]
    struct V2 {
        #[setting(default = 16)]
        size: u8,
        #[setting(default = false)]
        compact: bool,
        #[setting(default = true)]
        hints: bool,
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
            .ends_with("# size: 16\n\ncompact: true\n\n# hints: true\n")
    );
}

#[test]
fn runtime_only_fields_fail_before_any_write() {
    #[derive(Clone, PartialEq, Serialize, Deserialize, Settings)]
    struct Bad {
        #[setting(default = true)]
        enabled: bool,
        #[serde(skip)]
        #[setting(default = None)]
        last_checked: Option<u64>,
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.yaml");
    assert!(matches!(Store::<Bad>::open(&path), Err(Error::Schema(_))));
    assert!(!path.exists());
}

#[test]
fn problems_name_their_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.yaml");
    for (broken, problem) in [
        ("size: 21", "line 3: size must be between 11 and 20"),
        ("size: 14\nzebra: 1\napple: 1", "line 4: unknown key zebra"),
        (
            "enabled: false\nsize: [14]",
            "line 4: size must be a scalar",
        ),
        (
            "size: 12\n\nmotion: maybe",
            "line 5: motion: unknown variant",
        ),
        ("enabled: 1\nsize: 99", "line 3: enabled: invalid type"),
        ("size: 14\nsize: 15", "line 4"),
        ("enabled: true\nsize: [", "line 4"),
    ] {
        fs::write(&path, format!("# mine\n\n{broken}\n")).unwrap();
        let store = Store::<Prefs>::open(&path).unwrap();
        let told = store.problem().unwrap().lines().next().unwrap();
        assert!(told.contains(problem), "{broken}: {told}");
    }
}
