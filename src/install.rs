use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};

use crate::cache::zip_path;
use crate::ecosystem::{Rule, Tracking};
use crate::fsutil::{join_safe, remove_any, safe_relative, walk_files};
use crate::ident::{PackageId, VersionId};
use crate::profile::{InstalledMod, Profile};

const SKIPPED_ROOT_FILES: [&str; 4] = ["manifest.json", "readme.md", "icon.png", "changelog.md"];
const DISABLED_SUFFIX: &str = ".old";
const STATE_DIR: &str = "_state";

pub struct Layout<'a> {
    pub rules: &'a [Rule],
    pub loader_root: Option<&'a str>,
}

fn flatten(rules: &[Rule]) -> Vec<&Rule> {
    let mut all = Vec::new();
    for rule in rules {
        all.push(rule);
        all.extend(flatten(&rule.sub_rules));
    }
    all
}

fn state_file(profile: &Profile, package: &PackageId) -> PathBuf {
    profile.dir.join(STATE_DIR).join(format!("{package}.yml"))
}

fn read_state(profile: &Profile, package: &PackageId) -> Vec<PathBuf> {
    let Ok(text) = fs::read_to_string(state_file(profile, package)) else {
        return Vec::new();
    };
    let names: Vec<String> = serde_yaml_ng::from_str(&text).unwrap_or_default();
    names
        .iter()
        .filter_map(|name| safe_relative(name))
        .map(|relative| profile.dir.join(relative))
        .collect()
}

fn write_state(profile: &Profile, package: &PackageId, relative: &[String]) -> Result<()> {
    if relative.is_empty() {
        return Ok(());
    }
    let path = state_file(profile, package);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_yaml_ng::to_string(relative)?)?;
    Ok(())
}

fn owned_dirs(profile: &Profile, package: &PackageId, rules: &[Rule]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = flatten(rules)
        .into_iter()
        .filter(|rule| matches!(rule.tracking, Tracking::Subdir | Tracking::SubdirNoFlatten))
        .filter_map(|rule| safe_relative(&rule.route))
        .map(|route| profile.dir.join(route).join(&package.0))
        .collect();
    dirs.sort();
    dirs.dedup();
    dirs
}

fn owned_files(profile: &Profile, package: &PackageId, rules: &[Rule]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for dir in owned_dirs(profile, package, rules) {
        files.extend(walk_files(&dir));
    }
    for tracked in read_state(profile, package) {
        let disabled = disabled_name(&tracked);
        if tracked.is_file() {
            files.push(tracked);
        } else if disabled.is_file() {
            files.push(disabled);
        }
    }
    files
}

fn disabled_name(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(DISABLED_SUFFIX);
    PathBuf::from(name)
}

fn is_disabled(path: &Path) -> bool {
    path.to_string_lossy().ends_with(DISABLED_SUFFIX)
}

fn strip_disabled(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    PathBuf::from(text.strip_suffix(DISABLED_SUFFIX).unwrap_or(&text))
}

struct Placement<'a> {
    rule: &'a Rule,
    matched_dir: Option<usize>,
}

fn place<'a>(parts: &[String], rules: &[&'a Rule], default: &'a Rule) -> Placement<'a> {
    let (file, dirs) = parts.split_last().expect("a file has a name");
    for (index, dir) in dirs.iter().enumerate() {
        if let Some(rule) = rules.iter().find(|rule| {
            !rule.last_component().is_empty() && rule.last_component().eq_ignore_ascii_case(dir)
        }) {
            return Placement {
                rule,
                matched_dir: Some(index),
            };
        }
    }
    let lower = file.to_lowercase();
    let by_extension = rules
        .iter()
        .flat_map(|rule| {
            rule.extensions
                .iter()
                .map(move |extension| (*rule, extension))
        })
        .filter(|(_, extension)| !extension.is_empty() && lower.ends_with(extension.as_str()))
        .max_by_key(|(_, extension)| extension.len());
    match by_extension {
        Some((rule, _)) => Placement {
            rule,
            matched_dir: None,
        },
        None => Placement {
            rule: default,
            matched_dir: None,
        },
    }
}

pub fn install(
    profile: &mut Profile,
    id: &VersionId,
    source: &Path,
    layout: &Layout,
) -> Result<()> {
    let previous = profile.has(&id.package).cloned();
    if previous.is_some() {
        remove_files(profile, &id.package, layout.rules)?;
    }
    match layout.loader_root {
        Some(root) => install_loader(profile, source, root)?,
        None => install_mod(profile, id, source, layout.rules)?,
    }
    let entry = InstalledMod {
        id: id.clone(),
        enabled: true,
    };
    match profile
        .mods
        .iter()
        .position(|installed| installed.id.package == id.package)
    {
        Some(index) => profile.mods[index] = entry,
        None => profile.mods.push(entry),
    }
    profile.save()?;
    if previous.is_some_and(|installed| !installed.enabled) && layout.loader_root.is_none() {
        set_enabled(profile, &id.package, false, layout.rules)?;
    }
    Ok(())
}

fn install_loader(profile: &Profile, source: &Path, root: &str) -> Result<()> {
    let base = if root.is_empty() {
        source.to_path_buf()
    } else {
        fs::read_dir(source)?
            .flatten()
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(root)
                    && entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false)
            })
            .map(|entry| entry.path())
            .ok_or_else(|| anyhow!("the loader package has no {root} folder"))?
    };
    for file in walk_files(&base) {
        let relative = file.strip_prefix(&base)?;
        let top_level = relative.components().count() == 1;
        let name = relative.to_string_lossy().to_lowercase();
        if top_level && SKIPPED_ROOT_FILES.contains(&name.as_str()) {
            continue;
        }
        let target = join_safe(&profile.dir, relative)?;
        if target.exists() && name.ends_with(".cfg") {
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&file, &target).with_context(|| format!("copying {}", relative.display()))?;
    }
    Ok(())
}

fn install_mod(profile: &Profile, id: &VersionId, source: &Path, rules: &[Rule]) -> Result<()> {
    let all = flatten(rules);
    let default = all
        .iter()
        .find(|rule| rule.is_default)
        .or_else(|| all.first())
        .copied()
        .ok_or_else(|| anyhow!("the game has no install rules"))?;
    let package = &id.package.0;
    let mut tracked: Vec<String> = Vec::new();
    let mut zip_routes: Vec<&Rule> = Vec::new();

    for file in walk_files(source) {
        let relative = file.strip_prefix(source)?;
        let parts: Vec<String> = relative
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        if parts.len() == 1 && SKIPPED_ROOT_FILES.contains(&parts[0].to_lowercase().as_str()) {
            continue;
        }
        let placement = place(&parts, &all, default);
        let route = safe_relative(&placement.rule.route).ok_or_else(|| {
            anyhow!(
                "the install rule route {:?} is not safe",
                placement.rule.route
            )
        })?;
        let remainder: PathBuf = match placement.matched_dir {
            Some(index) => parts[index + 1..].iter().collect(),
            None => parts.iter().collect(),
        };
        let full: PathBuf = parts.iter().collect();
        let target = match placement.rule.tracking {
            Tracking::Subdir => profile.dir.join(&route).join(package).join(&remainder),
            Tracking::SubdirNoFlatten => profile.dir.join(&route).join(package).join(&full),
            Tracking::None | Tracking::State => profile.dir.join(&route).join(&remainder),
            Tracking::PackageZip => {
                if !zip_routes
                    .iter()
                    .any(|known| known.route == placement.rule.route)
                {
                    zip_routes.push(placement.rule);
                }
                continue;
            }
        };
        if placement.rule.tracking == Tracking::None && target.exists() {
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&file, &target).with_context(|| format!("copying {}", relative.display()))?;
        if placement.rule.tracking == Tracking::State {
            tracked.push(
                target
                    .strip_prefix(&profile.dir)?
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }

    for rule in zip_routes {
        let route = safe_relative(&rule.route).ok_or_else(|| anyhow!("unsafe route"))?;
        let target = profile.dir.join(route).join(format!("{package}.zip"));
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(zip_path(source), &target).context("copying the package zip")?;
        tracked.push(
            target
                .strip_prefix(&profile.dir)?
                .to_string_lossy()
                .into_owned(),
        );
    }
    write_state(profile, &id.package, &tracked)
}

fn remove_files(profile: &Profile, package: &PackageId, rules: &[Rule]) -> Result<()> {
    for dir in owned_dirs(profile, package, rules) {
        remove_any(&dir)?;
    }
    for file in read_state(profile, package) {
        remove_any(&file)?;
        remove_any(&disabled_name(&file))?;
    }
    remove_any(&state_file(profile, package))?;
    Ok(())
}

pub fn remove(profile: &mut Profile, id: &PackageId, rules: &[Rule]) -> Result<()> {
    remove_files(profile, id, rules)?;
    profile.mods.retain(|installed| installed.id.package != *id);
    profile.save()
}

pub fn set_enabled(
    profile: &mut Profile,
    id: &PackageId,
    enabled: bool,
    rules: &[Rule],
) -> Result<()> {
    if profile.has(id).is_none() {
        bail!("{id} is not installed in this profile");
    }
    for file in owned_files(profile, id, rules) {
        if enabled && is_disabled(&file) {
            fs::rename(&file, strip_disabled(&file))?;
        } else if !enabled && !is_disabled(&file) {
            fs::rename(&file, disabled_name(&file))?;
        }
    }
    if let Some(installed) = profile
        .mods
        .iter_mut()
        .find(|installed| installed.id.package == *id)
    {
        installed.enabled = enabled;
    }
    profile.save()
}
