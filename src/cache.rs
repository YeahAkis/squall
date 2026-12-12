use std::fs::{self, File};
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use zip::ZipArchive;

use crate::catalog::{download_url, Catalog};
use crate::fsutil::{partial_path, remove_any, safe_relative};
use crate::ident::VersionId;
use crate::net::Http;
use crate::paths::Paths;

pub fn package_dir(paths: &Paths, id: &VersionId) -> PathBuf {
    paths
        .cache
        .join("packages")
        .join(&id.package.0)
        .join(id.version.to_string())
}

pub fn zip_path(dir: &Path) -> PathBuf {
    let name = dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    dir.with_file_name(format!("{name}.zip"))
}

pub fn fetch(http: &dyn Http, paths: &Paths, catalog: &Catalog, id: &VersionId) -> Result<PathBuf> {
    let dir = package_dir(paths, id);
    if dir.is_dir() {
        return Ok(dir);
    }
    let (owner, name) = match catalog.get(&id.package) {
        Some(package) => (package.owner.clone(), package.name.clone()),
        None => (
            id.package.owner().to_string(),
            id.package.name().to_string(),
        ),
    };
    let zip = zip_path(&dir);
    let partial_zip = partial_path(&zip);
    let partial = partial_path(&dir);
    if let Some(parent) = dir.parent() {
        fs::create_dir_all(parent)?;
    }
    remove_any(&partial)?;
    let unpacked = http
        .download(&download_url(id, &owner, &name), &partial_zip)
        .with_context(|| format!("downloading {id}"))
        .and_then(|()| {
            extract(File::open(&partial_zip)?, &partial).with_context(|| format!("unpacking {id}"))
        });
    if let Err(error) = unpacked {
        let _ = remove_any(&partial);
        let _ = remove_any(&partial_zip);
        return Err(error);
    }
    fs::rename(&partial_zip, &zip).with_context(|| format!("finishing {id}"))?;
    fs::rename(&partial, &dir).with_context(|| format!("finishing {id}"))?;
    Ok(dir)
}

pub fn extract(source: impl Read + Seek, dest: &Path) -> Result<()> {
    let mut archive = ZipArchive::new(source).context("the file is not a zip archive")?;
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let name = entry
            .name()
            .map_err(|error| anyhow!("the archive has an unreadable name: {error}"))?
            .into_owned();
        let relative = safe_relative(&name)
            .ok_or_else(|| anyhow!("the archive contains an unsafe path: {name}"))?;
        let link = entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000);
        entries.push((index, relative, entry.is_dir(), link));
    }
    if entries.is_empty() {
        bail!("the archive is empty");
    }
    fs::create_dir_all(dest)?;
    for (index, relative, is_dir, link) in entries {
        let target = dest.join(&relative);
        if is_dir {
            fs::create_dir_all(&target)?;
            continue;
        }
        if link {
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut entry = archive.by_index(index)?;
        let mut file = File::create(&target)?;
        io::copy(&mut entry, &mut file)?;
    }
    Ok(())
}
