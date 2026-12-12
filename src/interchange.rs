use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::fsutil::{safe_relative, walk_files, write_atomic};
use crate::ident::{PackageId, Version, VersionId};
use crate::net::{status_of, Http, PostError};
use crate::profile::{read_mods, InstalledMod, Profile};

pub const GET_URL: &str = "https://thunderstore.io/api/experimental/legacyprofile/get/";
pub const CREATE_URL: &str = "https://thunderstore.io/api/experimental/legacyprofile/create/";
const CODE_PREFIX: &str = "#r2modman";
const MANIFEST_NAME: &str = "export.r2x";
const CONFIG_PREFIX: &str = "config";
const FILE_EXTENSIONS: [&str; 6] = ["cfg", "txt", "json", "yml", "yaml", "ini"];
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub name: String,
    pub community: Option<String>,
    pub mods: Vec<InstalledMod>,
}

#[derive(Debug)]
pub struct Pack {
    pub manifest: Manifest,
    pub files: TempDir,
}

#[derive(Debug)]
pub enum ShareError {
    TooLarge,
    Other(anyhow::Error),
}

impl Display for ShareError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            ShareError::TooLarge => {
                formatter.write_str("the profile is too large to share as a code")
            }
            ShareError::Other(error) => Display::fmt(error, formatter),
        }
    }
}

impl Error for ShareError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct R2Profile {
    pub name: String,
    pub dir: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct R2x {
    #[serde(rename = "profileName")]
    profile_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    community: Option<String>,
    #[serde(default)]
    mods: Vec<R2xMod>,
}

#[derive(Serialize, Deserialize)]
struct R2xMod {
    name: String,
    version: Version,
    #[serde(default = "enabled_by_default")]
    enabled: bool,
}

fn enabled_by_default() -> bool {
    true
}

pub fn parse_manifest(text: &str) -> Result<Manifest> {
    let parsed: R2x = serde_yaml_ng::from_str(text).context("export.r2x is not readable")?;
    let mods = parsed
        .mods
        .into_iter()
        .filter(|entry| entry.name.contains('-'))
        .map(|entry| InstalledMod {
            id: VersionId {
                package: PackageId(entry.name),
                version: entry.version,
            },
            enabled: entry.enabled,
        })
        .collect();
    Ok(Manifest {
        name: parsed.profile_name,
        community: parsed.community,
        mods,
    })
}

fn manifest_text(manifest: &Manifest) -> Result<String> {
    let value = R2x {
        profile_name: manifest.name.clone(),
        community: manifest.community.clone(),
        mods: manifest
            .mods
            .iter()
            .map(|installed| R2xMod {
                name: installed.id.package.0.clone(),
                version: installed.id.version,
                enabled: installed.enabled,
            })
            .collect(),
    };
    Ok(serde_yaml_ng::to_string(&value)?)
}

fn allowed_extension(path: &Path) -> bool {
    path.extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .is_some_and(|extension| FILE_EXTENSIONS.contains(&extension.as_str()))
}

fn allowed_pack_file(relative: &Path) -> bool {
    let name = relative
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut parts = relative.components();
    let top = parts
        .next()
        .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let at_root = parts.next().is_none();
    name != MANIFEST_NAME
        && name != "mods.yml"
        && top != "_state"
        && !(at_root && name == "doorstop_config.ini")
        && allowed_extension(relative)
}

fn read_pack(source: impl Read + Seek) -> Result<Pack> {
    let mut archive = ZipArchive::new(source).context("the file is not a modpack archive")?;
    let manifest_text = {
        let mut entry = archive
            .by_name(MANIFEST_NAME)
            .map_err(|_| anyhow!("the modpack has no {MANIFEST_NAME}"))?;
        let mut text = String::new();
        entry.read_to_string(&mut text)?;
        text
    };
    let manifest = parse_manifest(&manifest_text)?;
    let files = TempDir::new()?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if entry.is_dir() || entry.size() > MAX_FILE_BYTES {
            continue;
        }
        let Ok(name) = entry.name().map(|name| name.into_owned()) else {
            continue;
        };
        let Some(relative) = safe_relative(&name) else {
            continue;
        };
        if !allowed_pack_file(&relative) {
            continue;
        }
        let target = files.path().join(&relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = File::create(&target)?;
        io::copy(&mut entry, &mut file)?;
    }
    Ok(Pack { manifest, files })
}

pub fn read_file(path: &Path) -> Result<Pack> {
    let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    read_pack(file)
}

pub fn read_code(http: &dyn Http, code: &str) -> Result<Pack> {
    let code = code.trim();
    if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        bail!("that does not look like a profile code");
    }
    let body = http
        .get(&format!("{GET_URL}{code}/"))
        .map_err(|error| match status_of(&error) {
            Some(400) | Some(404) => anyhow!("that code is invalid or expired"),
            _ => error.context("fetching the profile code"),
        })?;
    let text = String::from_utf8_lossy(&body);
    let Some(rest) = text.trim_start().strip_prefix(CODE_PREFIX) else {
        bail!("that is not a profile code");
    };
    let encoded: String = rest.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = STANDARD
        .decode(encoded.as_bytes())
        .map_err(|_| anyhow!("the profile code is damaged"))?;
    read_pack(Cursor::new(bytes))
}

pub fn apply_files(pack: &Pack, profile: &Profile) -> Result<()> {
    for file in walk_files(pack.files.path()) {
        let relative = file.strip_prefix(pack.files.path())?;
        if !allowed_pack_file(relative) {
            continue;
        }
        let target = match relative.strip_prefix(CONFIG_PREFIX) {
            Ok(rest) if !rest.as_os_str().is_empty() => {
                profile.dir.join("BepInEx").join("config").join(rest)
            }
            _ => profile.dir.join(relative),
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&file, &target).with_context(|| format!("copying {}", relative.display()))?;
    }
    Ok(())
}

fn exportable_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let config_dir = dir.join("BepInEx").join("config");
    let mut found = Vec::new();
    for file in walk_files(dir) {
        let Ok(relative) = file.strip_prefix(dir) else {
            continue;
        };
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        let name = parts
            .last()
            .map(|name| name.to_lowercase())
            .unwrap_or_default();
        let top = parts.first().map(String::as_str).unwrap_or("");
        let second = parts.get(1).map(String::as_str).unwrap_or("");
        let skipped = top == "dotnet"
            || (top == "BepInEx" && matches!(second, "core" | "cache"))
            || name == "manifest.json"
            || !allowed_pack_file(relative);
        if skipped {
            continue;
        }
        let archive_path = match file.strip_prefix(&config_dir) {
            Ok(rest) => format!("{CONFIG_PREFIX}/{}", slash_path(rest)),
            Err(_) => slash_path(relative),
        };
        found.push((archive_path, file));
    }
    found
}

fn slash_path(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn build_r2z(manifest: &Manifest, dir: &Path) -> Result<Vec<u8>> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    writer.start_file(MANIFEST_NAME, options)?;
    writer.write_all(manifest_text(manifest)?.as_bytes())?;
    for (archive_path, source) in exportable_files(dir) {
        writer.start_file(archive_path, options)?;
        writer.write_all(&fs::read(&source)?)?;
    }
    Ok(writer.finish()?.into_inner())
}

fn manifest_of(profile: &Profile, slug: &str) -> Manifest {
    Manifest {
        name: profile.name.clone(),
        community: Some(slug.to_string()),
        mods: profile.mods.clone(),
    }
}

pub fn write_file(profile: &Profile, slug: &str, dest: &Path) -> Result<()> {
    let bytes = build_r2z(&manifest_of(profile, slug), &profile.dir)?;
    write_atomic(dest, &bytes)
}

pub fn share(http: &dyn Http, profile: &Profile, slug: &str) -> Result<String, ShareError> {
    let bytes = build_r2z(&manifest_of(profile, slug), &profile.dir).map_err(ShareError::Other)?;
    let body = format!("{CODE_PREFIX}\n{}", STANDARD.encode(bytes));
    let reply = http
        .post(CREATE_URL, "application/octet-stream", body.as_bytes())
        .map_err(|error| match error {
            PostError::TooLarge => ShareError::TooLarge,
            PostError::Other(error) => ShareError::Other(error),
        })?;
    let value: serde_json::Value = serde_json::from_slice(&reply)
        .map_err(|error| ShareError::Other(anyhow!("unexpected reply when sharing: {error}")))?;
    value
        .get("key")
        .and_then(|key| key.as_str())
        .map(str::to_string)
        .ok_or_else(|| ShareError::Other(anyhow!("the server did not return a code")))
}

pub fn find_r2modman(config_home: &Path, home: &Path, folder: &str) -> Vec<R2Profile> {
    let mut roots = vec![config_home
        .join("r2modmanPlus-local")
        .join(folder)
        .join("profiles")];
    if let Ok(apps) = fs::read_dir(home.join(".var").join("app")) {
        for app in apps.flatten() {
            roots.push(
                app.path()
                    .join("config")
                    .join("r2modmanPlus-local")
                    .join(folder)
                    .join("profiles"),
            );
        }
    }
    let mut found: Vec<R2Profile> = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let is_dir = entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false);
            if is_dir && !found.iter().any(|known| known.dir == entry.path()) {
                found.push(R2Profile {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    dir: entry.path(),
                });
            }
        }
    }
    found.sort_by_key(|profile| profile.name.to_lowercase());
    found
}

pub fn read_r2modman(profile: &R2Profile) -> Result<Pack> {
    let mods = read_mods(&profile.dir)?;
    let files = TempDir::new()?;
    for (archive_path, source) in exportable_files(&profile.dir) {
        let Some(relative) = safe_relative(&archive_path) else {
            continue;
        };
        let target = files.path().join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&source, &target)?;
    }
    Ok(Pack {
        manifest: Manifest {
            name: profile.name.clone(),
            community: None,
            mods,
        },
        files,
    })
}
