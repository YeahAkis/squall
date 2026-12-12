mod common;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use common::{zip_bytes, FakeHttp};
use squall::ident::VersionId;
use squall::interchange::{apply_files, read_code, read_file, write_file, GET_URL};
use squall::paths::Paths;
use squall::profile::{self, InstalledMod, Profile};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

const SAMPLE: &[u8] = include_bytes!("fixtures/sample.r2x");

fn id(text: &str) -> VersionId {
    text.parse().unwrap()
}

fn sample_pack_bytes(extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut entries: Vec<(&str, &[u8])> = vec![("export.r2x", SAMPLE)];
    entries.extend_from_slice(extra);
    zip_bytes(&entries)
}

fn write_pack(dir: &Path, extra: &[(&str, &[u8])]) -> PathBuf {
    let path = dir.join("pack.r2z");
    fs::write(&path, sample_pack_bytes(extra)).unwrap();
    path
}

fn profile_with_files(root: &Path) -> Profile {
    let mut profile = profile::create(&Paths::under(root), "lethal-company", "Mine").unwrap();
    profile.mods = vec![
        InstalledMod {
            id: id("BepInEx-BepInExPack-5.4.2100"),
            enabled: true,
        },
        InstalledMod {
            id: id("x753-Mimics-2.7.4"),
            enabled: false,
        },
    ];
    profile.save().unwrap();
    let files: [(&str, &[u8]); 6] = [
        ("BepInEx/config/a.cfg", b"\x00binary\xffbytes"),
        ("BepInEx/config/sub/b.cfg", b"## nested"),
        ("BepInEx/plugins/x753-Mimics/settings.json", b"{\"a\":1}"),
        ("BepInEx/plugins/x753-Mimics/manifest.json", b"{}"),
        ("_state/thing.yml", b"- x"),
        ("doorstop_config.ini", b"[UnityDoorstop]"),
    ];
    for (path, body) in files {
        let target = profile.dir.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, body).unwrap();
    }
    fs::write(
        profile.dir.join("BepInEx/plugins/x753-Mimics/Mimics.dll"),
        b"dll",
    )
    .unwrap();
    profile
}

#[test]
fn export_round_trip() {
    let root = tempdir().unwrap();
    let profile = profile_with_files(root.path());
    let dest = root.path().join("out").join("mine.r2z");
    write_file(&profile, "lethal-company", &dest).unwrap();
    let pack = read_file(&dest).unwrap();
    assert_eq!(pack.manifest.name, "Mine");
    assert_eq!(pack.manifest.community.as_deref(), Some("lethal-company"));
    assert_eq!(pack.manifest.mods, profile.mods);
    assert_eq!(
        fs::read(pack.files.path().join("config/a.cfg")).unwrap(),
        b"\x00binary\xffbytes"
    );
    assert_eq!(
        fs::read(pack.files.path().join("config/sub/b.cfg")).unwrap(),
        b"## nested"
    );
    assert!(pack
        .files
        .path()
        .join("BepInEx/plugins/x753-Mimics/settings.json")
        .is_file());
    assert!(!pack
        .files
        .path()
        .join("BepInEx/plugins/x753-Mimics/manifest.json")
        .exists());
    assert!(!pack
        .files
        .path()
        .join("BepInEx/plugins/x753-Mimics/Mimics.dll")
        .exists());
    assert!(!pack.files.path().join("_state").exists());
    assert!(!pack.files.path().join("doorstop_config.ini").exists());
    assert!(!pack.files.path().join("mods.yml").exists());
}

trait ReadLossy {
    fn read_to_string_lossy(&self) -> String;
}

impl ReadLossy for PathBuf {
    fn read_to_string_lossy(&self) -> String {
        fs::read_to_string(self).unwrap_or_default()
    }
}

#[test]
fn unsafe_pack_files() {
    let root = tempdir().unwrap();
    let path = write_pack(
        root.path(),
        &[
            ("evil.dll", b"x"),
            ("../x.cfg", b"x"),
            ("/abs.cfg", b"x"),
            ("config/ok.cfg", b"ok"),
            ("mods.yml", b"- name: Hack-Thing"),
            ("export.r2x.cfg", b"fine"),
        ],
    );
    let pack = read_file(&path).unwrap();
    let target = profile::create(&Paths::under(root.path()), "lethal-company", "Copy").unwrap();
    apply_files(&pack, &target).unwrap();
    assert!(target.dir.join("BepInEx/config/ok.cfg").is_file());
    assert!(!target.dir.join("evil.dll").exists());
    assert!(!root.path().join("x.cfg").exists());
    assert!(!target.dir.parent().unwrap().join("x.cfg").exists());
    assert!(!pack.files.path().join("evil.dll").exists());
    assert!(!target
        .dir
        .join("mods.yml")
        .read_to_string_lossy()
        .contains("Hack"));
}

#[test]
fn decode_codes() {
    let url = format!("{GET_URL}abc-123/");
    let body = format!(
        "#r2modman\n{}",
        STANDARD.encode(sample_pack_bytes(&[("config/a.cfg", b"a")]))
    );
    let http = FakeHttp::new().with_page(&url, body.into_bytes());
    let pack = read_code(&http, " abc-123 ").unwrap();
    assert_eq!(pack.manifest.mods.len(), 3);
    assert!(pack.files.path().join("config/a.cfg").is_file());

    let plain = FakeHttp::new().with_page(&url, b"hello".to_vec());
    assert!(read_code(&plain, "abc-123").is_err());

    let gone = FakeHttp::new().with_status(&url, 404);
    let message = read_code(&gone, "abc-123").unwrap_err().to_string();
    assert!(message.contains("invalid or expired"), "{message}");

    assert!(read_code(&http, "../../etc").is_err());
    assert!(read_code(&http, "").is_err());
}

#[test]
fn imports_cannot_write_app_files() {
    let root = tempdir().unwrap();
    let path = write_pack(
        root.path(),
        &[
            ("_state/A-Mod.yml", b"- x"),
            ("./_State/B-Mod.yml", b"- x"),
            ("doorstop_config.ini", b"[x]"),
            ("Doorstop_Config.ini", b"[x]"),
            ("config/kept.ini", b"[x]"),
        ],
    );
    let pack = read_file(&path).unwrap();
    let profile = profile::create(&Paths::under(root.path()), "lc", "P").unwrap();
    apply_files(&pack, &profile).unwrap();
    assert!(!profile.dir.join("_state").exists());
    assert!(!profile.dir.join("_State").exists());
    assert!(!profile.dir.join("doorstop_config.ini").exists());
    assert!(!profile.dir.join("Doorstop_Config.ini").exists());
    assert!(profile.dir.join("BepInEx/config/kept.ini").is_file());
}
