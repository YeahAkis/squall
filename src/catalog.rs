use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;

use anyhow::{anyhow, bail, Result};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};

use crate::ecosystem::Game;
use crate::fsutil::write_atomic;
use crate::ident::{PackageId, Version, VersionId};
use crate::net::Http;
use crate::paths::Paths;

const CACHE_FORMAT: u32 = 1;
const FETCH_THREADS: usize = 6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub version: Version,
    pub dependencies: Vec<VersionId>,
    pub size: u64,
    pub downloads: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Package {
    pub id: PackageId,
    pub name: String,
    pub owner: String,
    pub description: String,
    pub categories: Vec<String>,
    pub rating: i32,
    pub updated: i64,
    pub created: i64,
    pub deprecated: bool,
    pub nsfw: bool,
    pub pinned: bool,
    pub website: String,
    pub releases: Vec<Release>,
}

impl Package {
    pub fn latest(&self) -> &Release {
        &self.releases[0]
    }

    pub fn downloads(&self) -> u64 {
        self.releases.iter().map(|release| release.downloads).sum()
    }

    pub fn latest_id(&self) -> VersionId {
        VersionId {
            package: self.id.clone(),
            version: self.latest().version,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct CacheFile {
    format: u32,
    chunks: Vec<String>,
    packages: Vec<Package>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Downloads,
    Updated,
    Newest,
    Rating,
}

#[derive(Debug, Clone)]
pub struct Query {
    pub text: String,
    pub sort: Sort,
    pub category: Option<String>,
    pub nsfw: bool,
    pub deprecated: bool,
}

impl Default for Query {
    fn default() -> Query {
        Query {
            text: String::new(),
            sort: Sort::Downloads,
            category: None,
            nsfw: false,
            deprecated: false,
        }
    }
}

pub struct Catalog {
    packages: Vec<Package>,
    by_id: HashMap<PackageId, usize>,
    name_keys: Vec<String>,
    owner_keys: Vec<String>,
    description_keys: Vec<String>,
    downloads: Vec<u64>,
    chunks: Vec<String>,
}

impl Catalog {
    pub fn from_packages(packages: Vec<Package>) -> Catalog {
        Catalog::build(packages, Vec::new())
    }

    fn build(mut packages: Vec<Package>, chunks: Vec<String>) -> Catalog {
        for package in &mut packages {
            package
                .releases
                .sort_by_key(|release| Reverse(release.version));
        }
        packages.retain(|package| !package.releases.is_empty());
        let by_id = packages
            .iter()
            .enumerate()
            .map(|(index, package)| (package.id.clone(), index))
            .collect();
        let name_keys = packages
            .iter()
            .map(|package| package.name.replace('_', " ").to_lowercase())
            .collect();
        let owner_keys = packages
            .iter()
            .map(|package| package.owner.to_lowercase())
            .collect();
        let description_keys = packages
            .iter()
            .map(|package| package.description.to_lowercase())
            .collect();
        let downloads = packages.iter().map(Package::downloads).collect();
        Catalog {
            downloads,
            packages,
            by_id,
            name_keys,
            owner_keys,
            description_keys,
            chunks,
        }
    }

    pub fn open(paths: &Paths, slug: &str) -> Option<Catalog> {
        let bytes = fs::read(cache_path(paths, slug)).ok()?;
        let file: CacheFile = postcard::from_bytes(&bytes).ok()?;
        if file.format != CACHE_FORMAT {
            return None;
        }
        Some(Catalog::build(file.packages, file.chunks))
    }

    pub fn sync(http: &dyn Http, paths: &Paths, game: &Game) -> Result<Option<Catalog>> {
        let index = decode(&http.get(&game.index_url)?)?;
        let chunks: Vec<String> = serde_json::from_slice(&index)
            .map_err(|error| anyhow!("the package index is not a list of chunks: {error}"))?;
        if let Some(existing) = read_chunks(paths, &game.slug) {
            if existing == chunks && Catalog::open(paths, &game.slug).is_some() {
                return Ok(None);
            }
        }
        let packages = fetch_chunks(http, &chunks)?;
        let catalog = Catalog::build(packages, chunks);
        catalog.save(paths, &game.slug)?;
        Ok(Some(catalog))
    }

    fn save(&self, paths: &Paths, slug: &str) -> Result<()> {
        let file = CacheFile {
            format: CACHE_FORMAT,
            chunks: self.chunks.clone(),
            packages: self.packages.clone(),
        };
        write_atomic(&cache_path(paths, slug), &postcard::to_allocvec(&file)?)?;
        write_atomic(
            &chunks_path(paths, slug),
            serde_json::to_string(&self.chunks)?.as_bytes(),
        )?;
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.packages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.packages.is_empty()
    }

    pub fn get(&self, id: &PackageId) -> Option<&Package> {
        self.by_id.get(id).map(|&index| &self.packages[index])
    }

    pub fn index_of(&self, id: &PackageId) -> Option<usize> {
        self.by_id.get(id).copied()
    }

    pub fn release(&self, id: &VersionId) -> Option<&Release> {
        self.get(&id.package)?
            .releases
            .iter()
            .find(|release| release.version == id.version)
    }

    pub fn at(&self, index: usize) -> &Package {
        &self.packages[index]
    }

    pub fn categories(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .packages
            .iter()
            .flat_map(|package| package.categories.iter().cloned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        names.sort_by_key(|name| name.to_lowercase());
        names
    }

    pub fn search(&self, query: &Query) -> Vec<usize> {
        let text = query.text.to_lowercase().replace('_', " ");
        let tokens: Vec<&str> = text.split_whitespace().collect();
        let mut hits: Vec<(u8, usize)> = Vec::new();
        for (index, package) in self.packages.iter().enumerate() {
            if package.nsfw && !query.nsfw {
                continue;
            }
            if package.deprecated && !query.deprecated {
                continue;
            }
            if let Some(category) = &query.category {
                if !package.categories.iter().any(|name| name == category) {
                    continue;
                }
            }
            let rank = if tokens
                .iter()
                .all(|token| self.name_keys[index].contains(token))
            {
                0
            } else if tokens.iter().all(|token| {
                self.name_keys[index].contains(token) || self.owner_keys[index].contains(token)
            }) {
                1
            } else if tokens.iter().all(|token| {
                self.name_keys[index].contains(token)
                    || self.owner_keys[index].contains(token)
                    || self.description_keys[index].contains(token)
            }) {
                2
            } else {
                continue;
            };
            hits.push((rank, index));
        }
        let packages = &self.packages;
        hits.sort_by(|&(rank_a, a), &(rank_b, b)| {
            let (left, right) = (&packages[a], &packages[b]);
            let order = match query.sort {
                Sort::Downloads => self.downloads[b].cmp(&self.downloads[a]),
                Sort::Updated => right.updated.cmp(&left.updated),
                Sort::Newest => right.created.cmp(&left.created),
                Sort::Rating => right.rating.cmp(&left.rating),
            };
            rank_a
                .cmp(&rank_b)
                .then(order)
                .then_with(|| self.name_keys[a].cmp(&self.name_keys[b]))
        });
        hits.into_iter().map(|(_, index)| index).collect()
    }
}

fn cache_path(paths: &Paths, slug: &str) -> PathBuf {
    paths.cache.join("catalog").join(format!("{slug}.bin"))
}

fn chunks_path(paths: &Paths, slug: &str) -> PathBuf {
    paths
        .cache
        .join("catalog")
        .join(format!("{slug}.chunks.json"))
}

fn read_chunks(paths: &Paths, slug: &str) -> Option<Vec<String>> {
    if !cache_path(paths, slug).exists() {
        return None;
    }
    serde_json::from_slice(&fs::read(chunks_path(paths, slug)).ok()?).ok()
}

pub fn download_url(id: &VersionId, owner: &str, name: &str) -> String {
    format!(
        "https://thunderstore.io/package/download/{owner}/{name}/{}/",
        id.version
    )
}

pub fn icon_url(id: &VersionId) -> String {
    format!("https://gcdn.thunderstore.io/live/repository/icons/{id}.png")
}

pub fn decode(bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        GzDecoder::new(bytes).read_to_end(&mut out)?;
        Ok(out)
    } else {
        Ok(bytes.to_vec())
    }
}

#[derive(Deserialize)]
struct RawPackage {
    #[serde(default)]
    name: String,
    #[serde(default)]
    full_name: String,
    #[serde(default)]
    owner: String,
    #[serde(default)]
    date_created: String,
    #[serde(default)]
    date_updated: String,
    #[serde(default)]
    rating_score: i32,
    #[serde(default)]
    is_pinned: bool,
    #[serde(default)]
    is_deprecated: bool,
    #[serde(default)]
    has_nsfw_content: bool,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    versions: Vec<RawVersion>,
}

#[derive(Deserialize)]
struct RawVersion {
    #[serde(default)]
    version_number: String,
    #[serde(default)]
    dependencies: Vec<String>,
    #[serde(default)]
    file_size: u64,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    description: String,
    #[serde(default)]
    website_url: String,
}

fn convert(raw: RawPackage) -> Option<Package> {
    let id = if raw.full_name.is_empty() {
        format!("{}-{}", raw.owner, raw.name)
    } else {
        raw.full_name.clone()
    };
    let (owner, name) = id.split_once('-')?;
    let mut description = String::new();
    let mut website = String::new();
    let mut best: Option<Version> = None;
    let mut releases = Vec::new();
    for version in raw.versions {
        let Ok(parsed) = version.version_number.parse::<Version>() else {
            continue;
        };
        if best.is_none_or(|current| parsed > current) {
            best = Some(parsed);
            description = version.description;
            website = version.website_url;
        }
        releases.push(Release {
            version: parsed,
            dependencies: version
                .dependencies
                .iter()
                .filter_map(|text| text.parse().ok())
                .collect(),
            size: version.file_size,
            downloads: version.downloads,
        });
    }
    if releases.is_empty() {
        return None;
    }
    Some(Package {
        name: name.to_string(),
        owner: owner.to_string(),
        id: PackageId(id),
        description,
        categories: raw.categories,
        rating: raw.rating_score,
        updated: parse_timestamp(&raw.date_updated),
        created: parse_timestamp(&raw.date_created),
        deprecated: raw.is_deprecated,
        nsfw: raw.has_nsfw_content,
        pinned: raw.is_pinned,
        website,
        releases,
    })
}

pub fn parse_timestamp(text: &str) -> i64 {
    let digits: Vec<i64> = text
        .get(..19)
        .unwrap_or("")
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect();
    let [year, month, day, hour, minute, second] = digits[..] else {
        return 0;
    };
    let shifted_year = if month <= 2 { year - 1 } else { year };
    let era = shifted_year.div_euclid(400);
    let year_of_era = shifted_year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    days * 86_400 + hour * 3600 + minute * 60 + second
}

fn parse_chunk(bytes: &[u8]) -> Result<Vec<Package>> {
    let json = decode(bytes)?;
    let raw: Vec<RawPackage> = serde_json::from_slice(&json)?;
    Ok(raw.into_iter().filter_map(convert).collect())
}

fn fetch_chunks(http: &dyn Http, chunks: &[String]) -> Result<Vec<Package>> {
    if chunks.is_empty() {
        bail!("the package index lists no chunks");
    }
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let results: Mutex<Vec<Option<Result<Vec<Package>>>>> =
        Mutex::new((0..chunks.len()).map(|_| None).collect());
    thread::scope(|scope| {
        for _ in 0..FETCH_THREADS.min(chunks.len()) {
            scope.spawn(|| loop {
                if failed.load(Ordering::Relaxed) {
                    return;
                }
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(url) = chunks.get(index) else {
                    return;
                };
                let outcome = http.get(url).and_then(|bytes| parse_chunk(&bytes));
                if outcome.is_err() {
                    failed.store(true, Ordering::Relaxed);
                }
                results.lock().unwrap()[index] = Some(outcome);
            });
        }
    });
    let mut packages = Vec::new();
    for (index, outcome) in results.into_inner().unwrap().into_iter().enumerate() {
        match outcome {
            Some(Ok(mut part)) => packages.append(&mut part),
            Some(Err(error)) => return Err(error.context(format!("fetching {}", chunks[index]))),
            None => bail!("a chunk was not fetched"),
        }
    }
    Ok(packages)
}
