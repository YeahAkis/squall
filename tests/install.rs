mod common;

use squall::ecosystem::{default_rules, Rule, Tracking};
use squall::ident::{PackageId, VersionId};
use squall::install::{install, remove, set_enabled, Layout};
use squall::paths::Paths;
use squall::profile::{self, Profile};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::{tempdir, TempDir};

fn source(files: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    for (path, body) in files {
        let target = dir.path().join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, body).unwrap();
    }
    dir
}

fn new_profile(root: &Path) -> Profile {
    profile::create(&Paths::under(root), "game", "Test").unwrap()
}

fn id(text: &str) -> VersionId {
    text.parse().unwrap()
}

fn package(text: &str) -> PackageId {
    PackageId(text.to_string())
}

fn mod_layout(rules: &[Rule]) -> Layout<'_> {
    Layout {
        rules,
        loader_root: None,
    }
}

fn read(profile: &Profile, path: &str) -> String {
    fs::read_to_string(profile.dir.join(path)).unwrap()
}

#[test]
fn root_dll() {
    let root = tempdir().unwrap();
    let mut profile = new_profile(root.path());
    let rules = default_rules();
    let pack = source(&[
        ("Mod.dll", "dll"),
        ("manifest.json", "{}"),
        ("README.md", "hi"),
        ("icon.png", "png"),
    ]);
    install(
        &mut profile,
        &id("Author-Mod-1.0.0"),
        pack.path(),
        &mod_layout(&rules),
    )
    .unwrap();
    assert_eq!(read(&profile, "BepInEx/plugins/Author-Mod/Mod.dll"), "dll");
    assert!(!profile
        .dir
        .join("BepInEx/plugins/Author-Mod/manifest.json")
        .exists());
    assert!(!profile
        .dir
        .join("BepInEx/plugins/Author-Mod/README.md")
        .exists());
    assert_eq!(profile.mods.len(), 1);
}

#[test]
fn nested_plugin_folders() {
    let rules = default_rules();
    for layout in ["BepInEx/plugins/x/Mod.dll", "plugins/x/Mod.dll"] {
        let root = tempdir().unwrap();
        let mut profile = new_profile(root.path());
        let pack = source(&[(layout, "dll")]);
        install(
            &mut profile,
            &id("Author-Mod-1.0.0"),
            pack.path(),
            &mod_layout(&rules),
        )
        .unwrap();
        assert_eq!(
            read(&profile, "BepInEx/plugins/Author-Mod/x/Mod.dll"),
            "dll",
            "{layout}"
        );
    }
}

#[test]
fn config_survives_reinstall() {
    let root = tempdir().unwrap();
    let mut profile = new_profile(root.path());
    let rules = default_rules();
    let pack = source(&[("Mod.dll", "dll"), ("config/a.cfg", "default")]);
    install(
        &mut profile,
        &id("Author-Mod-1.0.0"),
        pack.path(),
        &mod_layout(&rules),
    )
    .unwrap();
    assert_eq!(read(&profile, "BepInEx/config/a.cfg"), "default");
    fs::write(profile.dir.join("BepInEx/config/a.cfg"), "edited").unwrap();
    install(
        &mut profile,
        &id("Author-Mod-1.1.0"),
        pack.path(),
        &mod_layout(&rules),
    )
    .unwrap();
    assert_eq!(read(&profile, "BepInEx/config/a.cfg"), "edited");
    remove(&mut profile, &package("Author-Mod"), &rules).unwrap();
    assert_eq!(read(&profile, "BepInEx/config/a.cfg"), "edited");
    assert!(!profile.dir.join("BepInEx/plugins/Author-Mod").exists());
    assert!(profile.mods.is_empty());
}

#[test]
fn disable_and_enable() {
    let root = tempdir().unwrap();
    let mut profile = new_profile(root.path());
    let rules = default_rules();
    let pack = source(&[("Mod.dll", "dll"), ("x/Data.json", "{}")]);
    install(
        &mut profile,
        &id("Author-Mod-1.0.0"),
        pack.path(),
        &mod_layout(&rules),
    )
    .unwrap();
    set_enabled(&mut profile, &package("Author-Mod"), false, &rules).unwrap();
    assert!(profile
        .dir
        .join("BepInEx/plugins/Author-Mod/Mod.dll.old")
        .is_file());
    assert!(profile
        .dir
        .join("BepInEx/plugins/Author-Mod/x/Data.json.old")
        .is_file());
    assert!(!profile
        .dir
        .join("BepInEx/plugins/Author-Mod/Mod.dll")
        .exists());
    assert!(!profile.mods[0].enabled);
    let on_disk = fs::read_to_string(profile.dir.join("mods.yml")).unwrap();
    assert!(on_disk.contains("enabled: false"));
    set_enabled(&mut profile, &package("Author-Mod"), true, &rules).unwrap();
    assert!(profile
        .dir
        .join("BepInEx/plugins/Author-Mod/Mod.dll")
        .is_file());
    assert!(profile.mods[0].enabled);
}

#[test]
fn profile_names() {
    let root = tempdir().unwrap();
    let paths = Paths::under(root.path());
    let evil = profile::create(&paths, "game", "a/b").unwrap();
    assert_eq!(evil.name, "a_b");
    let parent = profile::profiles_dir(&paths, "game");
    assert_eq!(evil.dir, parent.join("a_b"));
    let dotted = profile::create(&paths, "game", "..").unwrap();
    assert_eq!(dotted.dir.parent().unwrap(), parent);
    let first = profile::create(&paths, "game", "Friday").unwrap();
    fs::write(first.dir.join("marker"), "keep").unwrap();
    let second = profile::create(&paths, "game", "Friday").unwrap();
    let third = profile::create(&paths, "game", "friday").unwrap();
    assert_eq!(second.name, "Friday 2");
    assert_eq!(third.name, "friday 3");
    assert_eq!(
        fs::read_to_string(first.dir.join("marker")).unwrap(),
        "keep"
    );
}

#[test]
fn unsafe_routes() {
    let root = tempdir().unwrap();
    let mut profile = new_profile(root.path());
    let rules = vec![Rule {
        route: "../escape".into(),
        extensions: vec![".dll".into()],
        tracking: Tracking::Subdir,
        sub_rules: Vec::new(),
        is_default: true,
    }];
    let pack = source(&[("A.dll", "a")]);
    let result = install(
        &mut profile,
        &id("Author-Mod-1.0.0"),
        pack.path(),
        &mod_layout(&rules),
    );
    assert!(result.is_err());
    let escaped: PathBuf = profile.dir.parent().unwrap().join("escape");
    assert!(!escaped.exists());
}
