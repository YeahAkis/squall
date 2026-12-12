use std::collections::{HashMap, HashSet};

use crate::catalog::Catalog;
use crate::ident::{PackageId, Version, VersionId};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Resolution {
    pub install: Vec<VersionId>,
    pub missing: Vec<VersionId>,
}

struct Context<'a> {
    catalog: &'a Catalog,
    pinned: HashMap<PackageId, Version>,
    installed: HashMap<PackageId, Version>,
    chosen: HashMap<PackageId, Version>,
}

impl Context<'_> {
    fn satisfied(&self, dependency: &VersionId) -> bool {
        self.installed
            .get(&dependency.package)
            .is_some_and(|version| *version >= dependency.version)
    }

    fn pick(&self, dependency: &VersionId) -> Option<Version> {
        let package = self.catalog.get(&dependency.package)?;
        if package
            .releases
            .iter()
            .any(|release| release.version == dependency.version)
        {
            return Some(dependency.version);
        }
        package
            .releases
            .iter()
            .map(|release| release.version)
            .filter(|version| *version > dependency.version)
            .min()
    }
}

pub fn resolve(catalog: &Catalog, wanted: &[VersionId], installed: &[VersionId]) -> Resolution {
    let mut context = Context {
        catalog,
        pinned: wanted
            .iter()
            .map(|id| (id.package.clone(), id.version))
            .collect(),
        installed: HashMap::new(),
        chosen: HashMap::new(),
    };
    for id in installed {
        let entry = context
            .installed
            .entry(id.package.clone())
            .or_insert(id.version);
        if id.version > *entry {
            *entry = id.version;
        }
    }
    context.chosen = context.pinned.clone();

    let mut queue: Vec<VersionId> = wanted.to_vec();
    while let Some(id) = queue.pop() {
        let Some(release) = catalog.release(&id) else {
            continue;
        };
        for dependency in &release.dependencies {
            if context.pinned.contains_key(&dependency.package) || context.satisfied(dependency) {
                continue;
            }
            let Some(version) = context.pick(dependency) else {
                continue;
            };
            if context
                .chosen
                .get(&dependency.package)
                .is_some_and(|current| *current >= version)
            {
                continue;
            }
            context.chosen.insert(dependency.package.clone(), version);
            queue.push(VersionId {
                package: dependency.package.clone(),
                version,
            });
        }
    }

    let mut resolution = Resolution::default();
    let mut visited = HashSet::new();
    for id in wanted {
        visit(&context, id, &mut visited, &mut resolution);
    }
    resolution
}

fn visit(
    context: &Context,
    id: &VersionId,
    visited: &mut HashSet<PackageId>,
    resolution: &mut Resolution,
) {
    if !visited.insert(id.package.clone()) {
        return;
    }
    let Some(release) = context.catalog.release(id) else {
        note_missing(resolution, id.clone());
        return;
    };
    for dependency in &release.dependencies {
        if let Some(version) = context.pinned.get(&dependency.package) {
            let target = VersionId {
                package: dependency.package.clone(),
                version: *version,
            };
            visit(context, &target, visited, resolution);
            continue;
        }
        if context.satisfied(dependency) {
            continue;
        }
        let version = context
            .chosen
            .get(&dependency.package)
            .copied()
            .or_else(|| context.pick(dependency));
        match version {
            Some(version) => {
                let target = VersionId {
                    package: dependency.package.clone(),
                    version,
                };
                visit(context, &target, visited, resolution);
            }
            None => note_missing(resolution, dependency.clone()),
        }
    }
    resolution.install.push(id.clone());
}

fn note_missing(resolution: &mut Resolution, id: VersionId) {
    if !resolution.missing.contains(&id) {
        resolution.missing.push(id);
    }
}

pub fn required(catalog: &Catalog, roots: &[PackageId], installed: &[VersionId]) -> Vec<PackageId> {
    let mut found = Vec::new();
    let mut seen: HashSet<&PackageId> = roots.iter().collect();
    let mut queue: Vec<&PackageId> = roots.iter().collect();
    while let Some(package) = queue.pop() {
        let release = installed
            .iter()
            .find(|id| id.package == *package)
            .and_then(|id| catalog.release(id));
        for dependency in release.map_or(&[][..], |release| &release.dependencies) {
            if seen.insert(&dependency.package) {
                queue.push(&dependency.package);
                found.push(dependency.package.clone());
            }
        }
    }
    found
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub installed: VersionId,
    pub latest: VersionId,
}

pub fn updates(catalog: &Catalog, installed: &[VersionId]) -> Vec<Update> {
    installed
        .iter()
        .filter_map(|id| {
            let package = catalog.get(&id.package)?;
            let latest = package.latest().version;
            (latest > id.version).then(|| Update {
                installed: id.clone(),
                latest: VersionId {
                    package: id.package.clone(),
                    version: latest,
                },
            })
        })
        .collect()
}

pub fn dependents(
    catalog: &Catalog,
    installed: &[VersionId],
    package: &PackageId,
) -> Vec<VersionId> {
    installed
        .iter()
        .filter(|id| id.package != *package)
        .filter(|id| {
            catalog.release(id).is_some_and(|release| {
                release
                    .dependencies
                    .iter()
                    .any(|dependency| dependency.package == *package)
            })
        })
        .cloned()
        .collect()
}
