use squall::launch::{build_launch, wrapper_path};
use squall::paths::Paths;
use squall::profile::{self, Profile};
use squall::steam::{Steam, SteamGame};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::tempdir;

fn native_profile(paths: &Paths, slug: &str) -> Profile {
    let profile = profile::create(paths, slug, "P").unwrap();
    let core = profile.dir.join("BepInEx/core");
    fs::create_dir_all(&core).unwrap();
    fs::write(core.join("BepInEx.Preloader.dll"), "dll").unwrap();
    fs::write(
        profile.dir.join("run_bepinex.sh"),
        "#!/bin/sh\necho modded\n",
    )
    .unwrap();
    profile
}

fn started(paths: &Paths, app_id: &str) -> String {
    let output = Command::new("sh")
        .arg(wrapper_path(paths))
        .args(["echo", "vanilla"])
        .env("SteamAppId", app_id)
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap()
}

fn launch(root: &Path, profile: &Profile, app_id: u32, modded: bool) {
    let steam = Steam {
        root: PathBuf::from(root),
        flatpak: false,
    };
    let game = SteamGame {
        dir: root.to_path_buf(),
        compat: root.to_path_buf(),
        proton: false,
    };
    build_launch(&steam, &Paths::under(root), profile, app_id, &game, modded).unwrap();
}

#[test]
fn native_args_stay_with_their_game() {
    let root = tempdir().unwrap();
    let paths = Paths::under(root.path());
    let first = native_profile(&paths, "a");
    fs::create_dir_all(&paths.data).unwrap();
    fs::write(paths.data.join("wrapper_args.txt"), "old").unwrap();
    launch(root.path(), &first, 10, true);
    assert!(started(&paths, "10").starts_with("modded"));
    assert_eq!(started(&paths, "20"), "vanilla\n");
    assert!(!paths.data.join("wrapper_args.txt").exists());

    let second = native_profile(&paths, "b");
    launch(root.path(), &second, 20, false);
    assert!(started(&paths, "10").starts_with("modded"));
    launch(root.path(), &first, 10, false);
    assert_eq!(started(&paths, "10"), "vanilla\n");
}
