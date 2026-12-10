use squall::launch::{doorstop_args, set_dll_override};
use squall::paths::Paths;
use squall::profile::{self, Profile};
use std::fs;
use std::path::Path;
use tempfile::tempdir;

const OVERRIDE: &str = "\"winhttp\"=\"native,builtin\"";

#[test]
fn adds_override() {
    let registry = "WINE REGISTRY Version 2\n\n[Software\\\\Wine\\\\DllOverrides] 1700000000\n#time=1\n\"*d3d9\"=\"native\"\n\n[Software\\\\Wine\\\\Other] 1\n\"x\"=\"y\"\n";
    let result = set_dll_override(registry, "winhttp");
    let lines: Vec<&str> = result.lines().collect();
    let section = lines
        .iter()
        .position(|line| line.starts_with("[Software\\\\Wine\\\\DllOverrides]"))
        .unwrap();
    let other = lines
        .iter()
        .position(|line| line.starts_with("[Software\\\\Wine\\\\Other]"))
        .unwrap();
    let at = lines.iter().position(|line| *line == OVERRIDE).unwrap();
    assert!(section < at && at < other);
    assert!(lines.contains(&"\"*d3d9\"=\"native\""));
}

#[test]
fn creates_section_once() {
    let registry = "WINE REGISTRY Version 2\n\n[Software\\\\Wine\\\\Other] 1\n\"x\"=\"y\"\n";
    let once = set_dll_override(registry, "winhttp");
    assert!(once.contains("[Software\\\\Wine\\\\DllOverrides]"));
    assert!(once.contains(OVERRIDE));
    assert!(once.contains("\"x\"=\"y\""));
    assert_eq!(set_dll_override(&once, "winhttp"), once);
}

fn profile_with_bepinex(root: &Path, doorstop: Option<&str>) -> Profile {
    let profile = profile::create(&Paths::under(root), "game", "P").unwrap();
    let core = profile.dir.join("BepInEx/core");
    fs::create_dir_all(&core).unwrap();
    fs::write(core.join("BepInEx.Preloader.dll"), "dll").unwrap();
    if let Some(version) = doorstop {
        fs::write(profile.dir.join(".doorstop_version"), version).unwrap();
    }
    fs::write(profile.dir.join("winhttp.dll"), "w").unwrap();
    fs::write(profile.dir.join("doorstop_config.ini"), "i").unwrap();
    profile
}

#[test]
fn doorstop_versions() {
    let root = tempdir().unwrap();
    let old = profile_with_bepinex(root.path(), None);
    let args = doorstop_args(&old.dir, false, true).unwrap();
    assert_eq!(
        &args[..3],
        ["--doorstop-enable", "true", "--doorstop-target"]
    );
    assert!(args[3].ends_with("BepInEx/core/BepInEx.Preloader.dll"));
    assert!(!args[3].starts_with("Z:"));

    let other = tempdir().unwrap();
    let new = profile_with_bepinex(other.path(), Some("4.3.0\n"));
    let args = doorstop_args(&new.dir, true, true).unwrap();
    assert_eq!(
        &args[..3],
        ["--doorstop-enabled", "true", "--doorstop-target-assembly"]
    );
    assert!(args[3].starts_with("Z:/"));
    assert_eq!(
        doorstop_args(&new.dir, true, false).unwrap(),
        ["--doorstop-enabled", "false"]
    );
    assert_eq!(
        doorstop_args(&old.dir, false, false).unwrap(),
        ["--doorstop-enable", "false"]
    );
}
