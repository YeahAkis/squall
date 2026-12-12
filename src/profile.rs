use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::fsutil::{dir_size, write_atomic};
use crate::ident::{PackageId, Version, VersionId};
use crate::paths::Paths;

pub const MODS_FILE: &str = "mods.yml";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledMod {
    pub id: VersionId,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: String,
    pub dir: PathBuf,
    pub mods: Vec<InstalledMod>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    name: String,
    #[serde(default, rename = "authorName", skip_serializing)]
    author_name: Option<String>,
    #[serde(rename = "versionNumber", alias = "version")]
    version: Version,
    #[serde(default = "enabled_by_default")]
    enabled: bool,
}

fn enabled_by_default() -> bool {
    true
}

impl Profile {
    pub fn has(&self, id: &PackageId) -> Option<&InstalledMod> {
        self.mods
            .iter()
            .find(|installed| installed.id.package == *id)
    }

    pub fn save(&self) -> Result<()> {
        let entries: Vec<Entry> = self
            .mods
            .iter()
            .map(|installed| Entry {
                name: installed.id.package.0.clone(),
                author_name: None,
                version: installed.id.version,
                enabled: installed.enabled,
            })
            .collect();
        let text = if entries.is_empty() {
            "[]\n".to_string()
        } else {
            serde_yaml_ng::to_string(&entries)?
        };
        write_atomic(&self.dir.join(MODS_FILE), text.as_bytes())
    }

    pub fn reload(&mut self) -> Result<()> {
        self.mods = read_mods(&self.dir)?;
        Ok(())
    }

    pub fn size(&self) -> u64 {
        dir_size(&self.dir)
    }

    pub fn ids(&self) -> Vec<VersionId> {
        self.mods
            .iter()
            .map(|installed| installed.id.clone())
            .collect()
    }
}

pub fn parse_mods(text: &str) -> Result<Vec<InstalledMod>> {
    let entries: Vec<Entry> = serde_yaml_ng::from_str(text).context("mods.yml is not readable")?;
    let mut mods = Vec::new();
    for entry in entries {
        let package = if entry.name.contains('-') {
            entry.name.clone()
        } else if let Some(author) = &entry.author_name {
            format!("{author}-{}", entry.name)
        } else {
            continue;
        };
        mods.push(InstalledMod {
            id: VersionId {
                package: PackageId(package),
                version: entry.version,
            },
            enabled: entry.enabled,
        });
    }
    Ok(mods)
}

pub fn read_mods(dir: &Path) -> Result<Vec<InstalledMod>> {
    match fs::read_to_string(dir.join(MODS_FILE)) {
        Ok(text) if text.trim().is_empty() => Ok(Vec::new()),
        Ok(text) => parse_mods(&text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error).context("mods.yml is not readable"),
    }
}

pub fn profiles_dir(paths: &Paths, slug: &str) -> PathBuf {
    paths.data.join(slug).join("profiles")
}

pub fn belongs_to(paths: &Paths, slug: &str, dir: &Path) -> bool {
    dir.parent() == Some(profiles_dir(paths, slug).as_path())
}

pub fn load(dir: &Path) -> Result<Profile> {
    let name = dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| anyhow!("{} is not a profile folder", dir.display()))?;
    Ok(Profile {
        name,
        dir: dir.to_path_buf(),
        mods: read_mods(dir)?,
    })
}

pub fn list(paths: &Paths, slug: &str) -> Result<Vec<Profile>> {
    let root = profiles_dir(paths, slug);
    let Ok(entries) = fs::read_dir(&root) else {
        return Ok(Vec::new());
    };
    let mut profiles = Vec::new();
    for entry in entries.flatten() {
        if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            if let Ok(profile) = load(&entry.path()) {
                profiles.push(profile);
            }
        }
    }
    profiles.sort_by_key(|profile| profile.name.to_lowercase());
    Ok(profiles)
}

pub fn unreadable(paths: &Paths, slug: &str) -> Vec<String> {
    let Ok(entries) = fs::read_dir(profiles_dir(paths, slug)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .filter(|entry| load(&entry.path()).is_err())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect()
}

pub fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|character| {
            if character.is_control() || "/\\:*?\"<>|".contains(character) {
                '_'
            } else {
                character
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c: char| c.is_whitespace() || c == '.');
    let shortened: String = trimmed.chars().take(64).collect();
    let result = shortened.trim_end().to_string();
    if result.is_empty() {
        "Profile".to_string()
    } else {
        result
    }
}

fn taken(root: &Path, name: &str) -> bool {
    let lower = name.to_lowercase();
    fs::read_dir(root)
        .map(|entries| {
            entries
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().to_lowercase() == lower)
        })
        .unwrap_or(false)
}

pub fn unique_name(root: &Path, wanted: &str) -> String {
    let base = sanitize_name(wanted);
    if !taken(root, &base) {
        return base;
    }
    (2..)
        .map(|number| format!("{base} {number}"))
        .find(|candidate| !taken(root, candidate))
        .unwrap_or(base)
}

pub fn create(paths: &Paths, slug: &str, name: &str) -> Result<Profile> {
    let root = profiles_dir(paths, slug);
    fs::create_dir_all(&root)?;
    let name = unique_name(&root, name);
    let dir = root.join(&name);
    fs::create_dir(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let profile = Profile {
        name,
        dir,
        mods: Vec::new(),
    };
    profile.save()?;
    Ok(profile)
}

pub fn rename(profile: &mut Profile, name: &str) -> Result<()> {
    let name = sanitize_name(name);
    if name == profile.name {
        return Ok(());
    }
    let root = profile
        .dir
        .parent()
        .ok_or_else(|| anyhow!("the profile has no folder"))?
        .to_path_buf();
    let same_but_case = name.to_lowercase() == profile.name.to_lowercase();
    if !same_but_case && taken(&root, &name) {
        bail!("a profile named {name:?} already exists");
    }
    let target = root.join(&name);
    fs::rename(&profile.dir, &target).context("renaming the profile")?;
    profile.dir = target;
    profile.name = name;
    Ok(())
}

pub fn delete(profile: Profile) -> Result<()> {
    let parent_is_profiles = profile
        .dir
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == "profiles");
    if !parent_is_profiles {
        bail!("refusing to delete {}", profile.dir.display());
    }
    fs::remove_dir_all(&profile.dir).context("deleting the profile")
}
