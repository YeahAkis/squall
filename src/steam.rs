use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use keyvalues_parser::{parse, Value, Vdf};

pub const FLATPAK_ID: &str = "com.valvesoftware.Steam";

#[derive(Debug, Clone)]
pub struct Steam {
    pub root: PathBuf,
    pub flatpak: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamGame {
    pub dir: PathBuf,
    pub compat: PathBuf,
    pub proton: bool,
}

impl Steam {
    pub fn locate(home: &Path) -> Option<Steam> {
        let flatpak_base = home.join(".var").join("app").join(FLATPAK_ID);
        let candidates = [
            (home.join(".local/share/Steam"), false),
            (home.join(".steam/steam"), false),
            (flatpak_base.join(".local/share/Steam"), true),
            (flatpak_base.join("data/Steam"), true),
        ];
        candidates
            .into_iter()
            .find(|(root, _)| root.join("steamapps").is_dir())
            .map(|(root, flatpak)| Steam { root, flatpak })
    }

    pub fn libraries(&self) -> Vec<PathBuf> {
        let mut libraries = vec![self.root.clone()];
        let files = [
            self.root.join("steamapps").join("libraryfolders.vdf"),
            self.root.join("config").join("libraryfolders.vdf"),
        ];
        for file in files {
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            for path in library_paths(&text) {
                if !libraries.contains(&path) {
                    libraries.push(path);
                }
            }
            break;
        }
        libraries
    }

    pub fn game(&self, app_id: u32) -> Option<SteamGame> {
        for library in self.libraries() {
            let steamapps = library.join("steamapps");
            let manifest = steamapps.join(format!("appmanifest_{app_id}.acf"));
            let Ok(text) = fs::read_to_string(&manifest) else {
                continue;
            };
            let Some(install_dir) = install_dir(&text) else {
                continue;
            };
            let dir = steamapps.join("common").join(install_dir);
            if !dir.is_dir() {
                continue;
            }
            return Some(SteamGame {
                proton: has_windows_executable(&dir),
                compat: steamapps.join("compatdata").join(app_id.to_string()),
                dir,
            });
        }
        None
    }

    pub fn command(&self) -> Command {
        if self.flatpak {
            let mut command = Command::new("flatpak");
            command.arg("run").arg(FLATPAK_ID);
            command
        } else {
            Command::new("steam")
        }
    }
}

fn library_paths(text: &str) -> Vec<PathBuf> {
    let Ok(parsed) = parse(text) else {
        return Vec::new();
    };
    let vdf = Vdf::from(parsed);
    let Value::Obj(folders) = &vdf.value else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    for values in folders.values() {
        for value in values {
            match value {
                Value::Str(path) => paths.push(PathBuf::from(path.as_ref())),
                Value::Obj(entry) => {
                    let path = entry
                        .get("path")
                        .and_then(|values| values.first())
                        .and_then(Value::get_str);
                    if let Some(path) = path {
                        paths.push(PathBuf::from(path));
                    }
                }
            }
        }
    }
    paths
}

fn install_dir(text: &str) -> Option<String> {
    let parsed = parse(text).ok()?;
    let vdf = Vdf::from(parsed);
    let Value::Obj(state) = &vdf.value else {
        return None;
    };
    state
        .get("installdir")
        .and_then(|values| values.first())
        .and_then(Value::get_str)
        .map(str::to_string)
        .filter(|name| !name.is_empty() && !name.contains('/') && name != "..")
}

fn has_windows_executable(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .path()
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
            })
        })
        .unwrap_or(false)
}
