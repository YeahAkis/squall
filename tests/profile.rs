use squall::paths::Paths;
use squall::profile;
use std::fs;
use tempfile::tempdir;

#[test]
fn unreadable_mod_lists_are_reported() {
    let root = tempdir().unwrap();
    let paths = Paths::under(root.path());
    let broken = profile::create(&paths, "lc", "Broken").unwrap();
    profile::create(&paths, "lc", "Fine").unwrap();
    fs::write(broken.dir.join(profile::MODS_FILE), ": not yaml [").unwrap();
    assert_eq!(profile::list(&paths, "lc").unwrap().len(), 1);
    assert_eq!(profile::unreadable(&paths, "lc"), ["Broken"]);

    fs::remove_file(broken.dir.join(profile::MODS_FILE)).unwrap();
    assert!(profile::read_mods(&broken.dir).unwrap().is_empty());
    fs::create_dir(broken.dir.join(profile::MODS_FILE)).unwrap();
    assert!(profile::read_mods(&broken.dir).is_err());
}
