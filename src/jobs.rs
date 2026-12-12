use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{anyhow, bail, Context, Result};
use directories::BaseDirs;

use crate::cache;
use crate::catalog::Catalog;
use crate::deps::{required, resolve};
use crate::ecosystem::{self, Game};
use crate::fsutil::dir_size;
use crate::ident::{PackageId, VersionId};
use crate::install::{self, Layout};
use crate::interchange::{self, Pack, R2Profile, ShareError};
use crate::launch;
use crate::net::Http;
use crate::paths::Paths;
use crate::profile::{self, Profile};
use crate::steam::Steam;

const DOWNLOAD_THREADS: usize = 4;

pub enum Job {
    LoadGames,
    Sync {
        game: Game,
    },
    Install {
        profile: PathBuf,
        game: Game,
        wanted: Vec<VersionId>,
    },
    Remove {
        profile: PathBuf,
        game: Game,
        id: PackageId,
    },
    SetEnabled {
        profile: PathBuf,
        game: Game,
        id: PackageId,
        enabled: bool,
    },
    Import {
        profile: PathBuf,
        game: Game,
        pack: Pack,
    },
    ReadCode(String),
    ReadFile(PathBuf),
    ReadR2(R2Profile),
    Share {
        profile: PathBuf,
        slug: String,
    },
    Launch {
        profile: PathBuf,
        game: Game,
        modded: bool,
    },
    Export {
        profile: PathBuf,
        slug: String,
        dest: PathBuf,
    },
    Measure(Vec<PathBuf>),
}

pub enum Event {
    Games(Vec<Game>, Arc<HashMap<PackageId, String>>),
    CatalogReady {
        slug: String,
        catalog: Arc<Catalog>,
    },
    SyncFinished {
        slug: String,
        error: Option<String>,
    },
    Progress {
        label: String,
        done: usize,
        total: usize,
    },
    ProfileChanged(Profile),
    Missing(Vec<VersionId>),
    Pack(Pack),
    Shared(String),
    ShareTooLarge,
    Launched,
    Exported(PathBuf),
    Sizes(Vec<(PathBuf, u64)>),
    Failed(String),
    Idle(Option<PathBuf>),
}

impl Job {
    pub fn profile(&self) -> Option<&Path> {
        match self {
            Job::Install { profile, .. }
            | Job::Remove { profile, .. }
            | Job::SetEnabled { profile, .. }
            | Job::Import { profile, .. }
            | Job::Share { profile, .. }
            | Job::Export { profile, .. }
            | Job::Launch { profile, .. } => Some(profile),
            _ => None,
        }
    }
}

struct Shared {
    paths: Paths,
    http: Arc<dyn Http>,
    catalogs: Mutex<HashMap<String, Arc<Catalog>>>,
    loaders: Mutex<Arc<HashMap<PackageId, String>>>,
    events: Sender<Event>,
    repaint: Arc<dyn Fn() + Send + Sync>,
}

impl Shared {
    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
        (self.repaint)();
    }

    fn catalog(&self, slug: &str) -> Option<Arc<Catalog>> {
        if let Some(found) = self.catalogs.lock().unwrap().get(slug) {
            return Some(found.clone());
        }
        let opened = Arc::new(Catalog::open(&self.paths, slug)?);
        self.catalogs
            .lock()
            .unwrap()
            .insert(slug.to_string(), opened.clone());
        Some(opened)
    }

    fn loaders(&self) -> Arc<HashMap<PackageId, String>> {
        self.loaders.lock().unwrap().clone()
    }
}

pub struct Jobs {
    light: Sender<Job>,
    heavy: Sender<Job>,
    files: Sender<Job>,
    events: Mutex<Receiver<Event>>,
}

impl Jobs {
    pub fn start(paths: Paths, http: Arc<dyn Http>, repaint: Arc<dyn Fn() + Send + Sync>) -> Jobs {
        let (event_sender, event_receiver) = channel();
        let shared = Arc::new(Shared {
            paths,
            http,
            catalogs: Mutex::new(HashMap::new()),
            loaders: Mutex::new(Arc::new(HashMap::new())),
            events: event_sender,
            repaint,
        });
        let light = spawn_worker(shared.clone());
        let heavy = spawn_worker(shared.clone());
        let files = spawn_worker(shared);
        Jobs {
            light,
            heavy,
            files,
            events: Mutex::new(event_receiver),
        }
    }

    pub fn submit(&self, job: Job) {
        let sender = match job {
            Job::Install { .. }
            | Job::Remove { .. }
            | Job::SetEnabled { .. }
            | Job::Import { .. } => &self.heavy,
            Job::Share { .. } | Job::Export { .. } | Job::Measure(_) => &self.files,
            _ => &self.light,
        };
        let _ = sender.send(job);
    }

    pub fn poll(&self) -> Vec<Event> {
        let receiver = self.events.lock().unwrap();
        receiver.try_iter().collect()
    }
}

fn spawn_worker(shared: Arc<Shared>) -> Sender<Job> {
    let (sender, receiver) = channel::<Job>();
    thread::spawn(move || {
        for job in receiver {
            let profile = job.profile().map(Path::to_path_buf);
            if let Err(error) = run(&shared, job) {
                shared.emit(Event::Failed(format!("{error:#}")));
            }
            shared.emit(Event::Idle(profile));
        }
    });
    sender
}

fn run(shared: &Shared, job: Job) -> Result<()> {
    match job {
        Job::LoadGames => {
            let schema = ecosystem::load_schema(shared.http.as_ref(), &shared.paths)?;
            let loaders = Arc::new(schema.loaders);
            *shared.loaders.lock().unwrap() = loaders.clone();
            shared.emit(Event::Games(schema.games, loaders));
        }
        Job::Sync { game } => sync(shared, &game),
        Job::Install {
            profile,
            game,
            wanted,
        } => {
            let mut profile = profile::load(&profile)?;
            let missing = install_into(shared, &mut profile, &game, wanted)?;
            shared.emit(Event::ProfileChanged(profile));
            if !missing.is_empty() {
                shared.emit(Event::Missing(missing));
            }
        }
        Job::Remove { profile, game, id } => {
            let mut profile = profile::load(&profile)?;
            install::remove(&mut profile, &id, &game.rules)?;
            shared.emit(Event::ProfileChanged(profile));
        }
        Job::SetEnabled {
            profile,
            game,
            id,
            enabled,
        } => {
            let mut profile = profile::load(&profile)?;
            install::set_enabled(&mut profile, &id, enabled, &game.rules)?;
            shared.emit(Event::ProfileChanged(profile));
        }
        Job::Import {
            profile,
            game,
            pack,
        } => {
            let mut profile = profile::load(&profile)?;
            let wanted: Vec<VersionId> = pack.manifest.mods.iter().map(|m| m.id.clone()).collect();
            let result = install_into(shared, &mut profile, &game, wanted);
            if let Ok(missing) = &result {
                for entry in pack.manifest.mods.iter().filter(|entry| !entry.enabled) {
                    if profile.has(&entry.id.package).is_some() {
                        install::set_enabled(&mut profile, &entry.id.package, false, &game.rules)?;
                    }
                }
                interchange::apply_files(&pack, &profile)?;
                if !missing.is_empty() {
                    shared.emit(Event::Missing(missing.clone()));
                }
            }
            shared.emit(Event::ProfileChanged(profile));
            result?;
        }
        Job::ReadCode(code) => {
            let pack = interchange::read_code(shared.http.as_ref(), &code)?;
            shared.emit(Event::Pack(pack));
        }
        Job::ReadFile(path) => {
            let pack = interchange::read_file(&path)?;
            shared.emit(Event::Pack(pack));
        }
        Job::ReadR2(found) => {
            let pack = interchange::read_r2modman(&found)?;
            shared.emit(Event::Pack(pack));
        }
        Job::Share { profile, slug } => {
            let profile = profile::load(&profile)?;
            match interchange::share(shared.http.as_ref(), &profile, &slug) {
                Ok(code) => shared.emit(Event::Shared(code)),
                Err(ShareError::TooLarge) => shared.emit(Event::ShareTooLarge),
                Err(ShareError::Other(error)) => return Err(error),
            }
        }
        Job::Export {
            profile,
            slug,
            dest,
        } => {
            let profile = profile::load(&profile)?;
            interchange::write_file(&profile, &slug, &dest).context("Could not save the file")?;
            shared.emit(Event::Exported(dest));
        }
        Job::Measure(dirs) => {
            let sizes = dirs
                .into_iter()
                .map(|dir| {
                    let size = dir_size(&dir);
                    (dir, size)
                })
                .collect();
            shared.emit(Event::Sizes(sizes));
        }
        Job::Launch {
            profile,
            game,
            modded,
        } => {
            let profile = profile::load(&profile)?;
            let home = BaseDirs::new()
                .map(|dirs| dirs.home_dir().to_path_buf())
                .ok_or_else(|| anyhow!("could not find the home folder"))?;
            let steam = Steam::locate(&home).ok_or_else(|| anyhow!("Steam was not found"))?;
            let installed = steam
                .game(game.steam_id)
                .ok_or_else(|| anyhow!("{} is not installed in Steam", game.name))?;
            launch::launch(
                &steam,
                &shared.paths,
                &profile,
                game.steam_id,
                &installed,
                modded,
            )?;
            shared.emit(Event::Launched);
        }
    }
    Ok(())
}

fn sync(shared: &Shared, game: &Game) {
    if let Some(cached) = shared.catalog(&game.slug) {
        shared.emit(Event::CatalogReady {
            slug: game.slug.clone(),
            catalog: cached,
        });
    }
    let outcome = Catalog::sync(shared.http.as_ref(), &shared.paths, game);
    let error = match outcome {
        Ok(Some(fresh)) => {
            let fresh = Arc::new(fresh);
            shared
                .catalogs
                .lock()
                .unwrap()
                .insert(game.slug.clone(), fresh.clone());
            shared.emit(Event::CatalogReady {
                slug: game.slug.clone(),
                catalog: fresh,
            });
            None
        }
        Ok(None) => None,
        Err(error) => Some(format!("{error:#}")),
    };
    shared.emit(Event::SyncFinished {
        slug: game.slug.clone(),
        error,
    });
}

pub fn pick_loader(catalog: &Catalog, loaders: &HashMap<PackageId, String>) -> Option<VersionId> {
    let mut best: Option<(usize, VersionId)> = None;
    for id in loaders.keys() {
        let Some(package) = catalog.get(id) else {
            continue;
        };
        let dependents = (0..catalog.len())
            .filter(|&index| {
                catalog
                    .at(index)
                    .latest()
                    .dependencies
                    .iter()
                    .any(|dependency| dependency.package == *id)
            })
            .count();
        let better = best.as_ref().is_none_or(|(count, _)| dependents > *count);
        if better {
            best = Some((dependents, package.latest_id()));
        }
    }
    best.map(|(_, id)| id)
}

fn install_into(
    shared: &Shared,
    profile: &mut Profile,
    game: &Game,
    mut wanted: Vec<VersionId>,
) -> Result<Vec<VersionId>> {
    let catalog = shared
        .catalog(&game.slug)
        .ok_or_else(|| anyhow!("the mod list for {} has not been downloaded yet", game.name))?;
    let loaders = shared.loaders();
    let has_loader = profile
        .mods
        .iter()
        .any(|installed| loaders.contains_key(&installed.id.package));
    if !has_loader {
        if let Some(loader) = pick_loader(&catalog, &loaders) {
            if !wanted.iter().any(|id| id.package == loader.package) {
                wanted.insert(0, loader);
            }
        }
    }
    let resolution = resolve(&catalog, &wanted, &profile.ids());
    let total = resolution.install.len();
    if total == 0 && !resolution.missing.is_empty() {
        return Ok(resolution.missing);
    }

    let folders = download_all(shared, &catalog, &resolution.install)?;
    for (index, (id, folder)) in resolution.install.iter().zip(&folders).enumerate() {
        shared.emit(Event::Progress {
            label: format!("Installing {}", id.package.name()),
            done: index,
            total,
        });
        let layout = Layout {
            rules: &game.rules,
            loader_root: loaders.get(&id.package).map(String::as_str),
        };
        install::install(profile, id, folder, &layout)?;
    }
    let roots: Vec<PackageId> = wanted
        .iter()
        .map(|id| id.package.clone())
        .filter(|package| {
            profile
                .has(package)
                .is_some_and(|installed| installed.enabled)
        })
        .collect();
    for package in required(&catalog, &roots, &profile.ids()) {
        if profile
            .has(&package)
            .is_some_and(|installed| !installed.enabled)
        {
            install::set_enabled(profile, &package, true, &game.rules)?;
        }
    }
    Ok(resolution.missing)
}

fn download_all(shared: &Shared, catalog: &Catalog, ids: &[VersionId]) -> Result<Vec<PathBuf>> {
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<Result<PathBuf>>>> =
        Mutex::new((0..ids.len()).map(|_| None).collect());
    thread::scope(|scope| {
        for _ in 0..DOWNLOAD_THREADS.min(ids.len()) {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(id) = ids.get(index) else {
                    return;
                };
                shared.emit(Event::Progress {
                    label: format!("Downloading {}", id.package.name()),
                    done: done.load(Ordering::Relaxed),
                    total: ids.len(),
                });
                let outcome = cache::fetch(shared.http.as_ref(), &shared.paths, catalog, id);
                done.fetch_add(1, Ordering::Relaxed);
                results.lock().unwrap()[index] = Some(outcome);
            });
        }
    });
    let mut folders = Vec::new();
    for (id, outcome) in ids.iter().zip(results.into_inner().unwrap()) {
        match outcome {
            Some(Ok(folder)) => folders.push(folder),
            Some(Err(error)) => bail!("could not get {}: {error:#}", id.package.name()),
            None => bail!("{id} was not downloaded"),
        }
    }
    Ok(folders)
}
