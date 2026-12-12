use std::collections::{HashMap, HashSet};
use std::fs;
use std::mem::{self, Discriminant};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use eframe::egui::{pos2, Color32, Context, CornerRadius, Rect, Ui, Visuals};
use eframe::{App as EframeApp, Frame};
use rfd::FileDialog;

use crate::catalog::{Catalog, Query, Sort};
use crate::cfg::Editor;
use crate::deps::{updates, Update};
use crate::ecosystem::Game;
use crate::fsutil::write_atomic;
use crate::ident::{PackageId, Version};
use crate::interchange::{Pack, R2Profile};
use crate::jobs::{Event, Job, Jobs};
use crate::launch;
use crate::net::Http;
use crate::palette::Palette;
use crate::paths::Paths;
use crate::profile::{self, Profile};
use crate::settings::Settings;
use crate::steam::Steam;

use super::chrome::{corner_radius, is_maximized, TITLE_HEIGHT};
use super::images::Images;
use super::theme::{self, Theme};
use super::Env;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Games,
    Game,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Mods,
    Browse,
    Config,
}

pub struct Toast {
    pub text: String,
    pub error: bool,
    pub born: f64,
}

pub struct ImportDialog {
    pub code: String,
    pub r2: Vec<R2Profile>,
    pub loading: bool,
}

pub struct Preview {
    pub pack: Option<Pack>,
    pub name: String,
}

pub enum ShareState {
    Working,
    Code(String),
    TooLarge,
}

pub enum Dialog {
    NewProfile(String),
    RenameProfile(String),
    DeleteProfile,
    Remove {
        id: PackageId,
        dependents: Vec<String>,
    },
    Import(ImportDialog),
    Preview(Preview),
    Share(ShareState),
}

pub enum FileChoice {
    Open(PathBuf),
    Save(PathBuf),
}

pub struct Browse {
    pub query: Query,
    pub results: Vec<usize>,
    pub dirty: bool,
}

pub struct GameView {
    pub game: Game,
    pub profiles: Vec<Profile>,
    pub current: usize,
    pub sizes: HashMap<PathBuf, u64>,
    pub tab: Tab,
    pub filter: String,
    pub browse: Browse,
    pub selected: Option<PackageId>,
    pub chosen_version: Option<Version>,
    pub config: Editor,
    pub collapsed: bool,
    pub updates: Vec<Update>,
    pub categories: Vec<String>,
}

impl GameView {
    pub fn profile(&self) -> &Profile {
        &self.profiles[self.current]
    }
}

pub struct App {
    pub ctx: Context,
    pub paths: Paths,
    pub env: Env,
    pub jobs: Jobs,
    pub images: Images,
    pub settings: Settings,
    pub theme: Theme,
    pub palette: Palette,
    pub palettes: HashMap<String, Palette>,
    pub screen: Screen,
    pub games: Vec<Game>,
    pub loaders: Arc<HashMap<PackageId, String>>,
    pub steam: Option<Steam>,
    pub installed_games: HashSet<u32>,
    pub games_loading: bool,
    pub games_filter: String,
    pub default_pending: bool,
    pub catalogs: HashMap<String, Arc<Catalog>>,
    pub syncing: HashSet<String>,
    pub sync_errors: HashMap<String, String>,
    pub view: Option<GameView>,
    pub progress: Option<(String, usize, usize)>,
    pub busy: usize,
    pub working: Vec<PathBuf>,
    pub pending_install: HashSet<PackageId>,
    pub toasts: Vec<Toast>,
    pub dialog: Option<Dialog>,
    pub file_sender: Sender<FileChoice>,
    pub file_receiver: Receiver<FileChoice>,
    pub previous_screen: Screen,
    pub neutral: bool,
    pub corner: u8,
    pub dialog_seen: Option<Discriminant<Dialog>>,
}

impl App {
    pub fn new(ctx: Context, paths: Paths, http: Arc<dyn Http>, env: Env) -> App {
        theme::install_fonts(&ctx);
        let palette = Palette::default();
        let theme = Theme::neutral();
        theme::apply(&ctx, &theme);
        let repaint = {
            let ctx = ctx.clone();
            Arc::new(move || ctx.request_repaint())
        };
        let jobs = Jobs::start(paths.clone(), http.clone(), repaint);
        jobs.submit(Job::LoadGames);
        let (file_sender, file_receiver) = channel();
        let images = Images::new(paths.clone(), http, ctx.clone());
        let settings = Settings::load(&paths);
        let palettes = load_palettes(&paths);
        let _ = launch::refresh_wrapper(&paths);
        App {
            steam: Steam::locate(&env.home),
            ctx,
            settings,
            palettes,
            paths,
            env,
            jobs,
            images,
            theme,
            palette,
            screen: Screen::Games,
            games: Vec::new(),
            loaders: Arc::new(HashMap::new()),
            installed_games: HashSet::new(),
            games_loading: true,
            games_filter: String::new(),
            default_pending: true,
            catalogs: HashMap::new(),
            syncing: HashSet::new(),
            sync_errors: HashMap::new(),
            view: None,
            progress: None,
            busy: 1,
            working: Vec::new(),
            pending_install: HashSet::new(),
            toasts: Vec::new(),
            dialog: None,
            file_sender,
            file_receiver,
            previous_screen: Screen::Games,
            neutral: true,
            corner: corner_radius(false),
            dialog_seen: None,
        }
    }

    pub fn submit(&mut self, job: Job) {
        self.busy += 1;
        self.working.extend(job.profile().map(Path::to_path_buf));
        self.jobs.submit(job);
    }

    pub fn refuse_while_working(&mut self, index: usize) -> bool {
        let busy = self
            .view
            .as_ref()
            .and_then(|view| view.profiles.get(index))
            .is_some_and(|profile| self.working.contains(&profile.dir));
        if busy {
            self.toast("Wait for this profile to finish its current task.", true);
        }
        busy
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        let born = self.ctx.input(|input| input.time);
        self.toasts.push(Toast {
            text: text.into(),
            error,
            born,
        });
    }

    pub fn catalog(&self) -> Option<Arc<Catalog>> {
        let slug = &self.view.as_ref()?.game.slug;
        self.catalogs.get(slug).cloned()
    }

    pub fn open_game(&mut self, game: Game) {
        let mut profiles = profile::list(&self.paths, &game.slug).unwrap_or_default();
        for name in profile::unreadable(&self.paths, &game.slug) {
            let message =
                format!("The profile \"{name}\" is hidden because its mods.yml can't be read.");
            self.toast(message, true);
        }
        if profiles.is_empty() {
            if let Ok(created) = profile::create(&self.paths, &game.slug, "Default") {
                profiles.push(created);
            }
        }
        let wanted = self.settings.last_profile.get(&game.slug).cloned();
        let current = wanted
            .and_then(|name| profiles.iter().position(|profile| profile.name == name))
            .unwrap_or(0);
        self.submit(Job::Measure(
            profiles.iter().map(|profile| profile.dir.clone()).collect(),
        ));
        let slug = game.slug.clone();
        self.syncing.insert(slug.clone());
        self.sync_errors.remove(&slug);
        self.submit(Job::Sync { game: game.clone() });
        self.view = Some(GameView {
            game,
            profiles,
            current,
            sizes: HashMap::new(),
            tab: Tab::Mods,
            filter: String::new(),
            browse: Browse {
                query: Query::default(),
                results: Vec::new(),
                dirty: true,
            },
            selected: None,
            chosen_version: None,
            config: Editor::default(),
            collapsed: false,
            updates: Vec::new(),
            categories: Vec::new(),
        });
        self.screen = Screen::Game;
        self.refresh_derived();
    }

    fn open_default_game(&mut self) {
        if !mem::take(&mut self.default_pending) || self.view.is_some() {
            return;
        }
        let game = self
            .games
            .iter()
            .find(|game| self.settings.is_default_game(&game.slug))
            .cloned();
        if let Some(game) = game {
            self.open_game(game);
        }
    }

    pub fn toggle_pin(&mut self, slug: &str) {
        self.settings.toggle_pin(slug);
        self.settings.order(&mut self.games, &self.installed_games);
        self.save_settings();
    }

    pub fn toggle_default_game(&mut self, slug: &str) {
        self.settings.toggle_default(slug);
        self.save_settings();
    }

    pub fn save_settings(&mut self) {
        if let Err(error) = self.settings.save(&self.paths) {
            self.toast(format!("Could not save settings: {error:#}"), true);
        }
    }

    pub fn leave_game(&mut self) {
        self.screen = Screen::Games;
        self.view = None;
        self.dialog = None;
    }

    pub fn refresh_derived(&mut self) {
        let catalog = self.catalog();
        let Some(view) = self.view.as_mut() else {
            return;
        };
        view.updates = match &catalog {
            Some(catalog) => updates(catalog, &view.profiles[view.current].ids()),
            None => Vec::new(),
        };
        view.categories = catalog
            .as_ref()
            .map(|catalog| catalog.categories())
            .unwrap_or_default();
        view.browse.dirty = true;
        view.browse.query.nsfw = self.settings.show_nsfw;
        view.browse.query.deprecated = self.settings.show_deprecated;
        view.config.refresh(&view.profiles[view.current].dir);
    }

    pub fn select_profile(&mut self, index: usize) {
        let Some(view) = self.view.as_mut() else {
            return;
        };
        if index >= view.profiles.len() {
            return;
        }
        view.current = index;
        view.selected = None;
        view.config.close();
        let slug = view.game.slug.clone();
        let name = view.profiles[index].name.clone();
        self.settings.last_profile.insert(slug, name);
        let _ = self.settings.save(&self.paths);
        self.refresh_derived();
    }

    pub fn save_config(&mut self) {
        let Some(view) = self.view.as_ref() else {
            return;
        };
        if let Err(error) = view.config.save() {
            let message = format!("Could not save the config: {error:#}");
            self.toast(message, true);
        }
    }

    pub fn pick_file(&self, save_name: Option<String>) {
        let sender = self.file_sender.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let dialog = FileDialog::new().add_filter("Profile", &["r2z", "zip"]);
            let choice = match save_name {
                Some(name) => dialog.set_file_name(name).save_file().map(FileChoice::Save),
                None => dialog.pick_file().map(FileChoice::Open),
            };
            if let Some(choice) = choice {
                let _ = sender.send(choice);
                ctx.request_repaint();
            }
        });
    }

    fn handle_events(&mut self) {
        for event in self.jobs.poll() {
            match event {
                Event::Games(games, loaders) => {
                    self.games_loading = false;
                    self.loaders = loaders;
                    if let Some(steam) = &self.steam {
                        self.installed_games = games
                            .iter()
                            .filter(|game| steam.game(game.steam_id).is_some())
                            .map(|game| game.steam_id)
                            .collect();
                    }
                    self.games = games;
                    self.settings.order(&mut self.games, &self.installed_games);
                    self.open_default_game();
                }
                Event::CatalogReady { slug, catalog } => {
                    self.catalogs.insert(slug, catalog);
                    self.refresh_derived();
                }
                Event::SyncFinished { slug, error } => {
                    self.syncing.remove(&slug);
                    if let Some(error) = error {
                        self.sync_errors.insert(slug, error);
                    }
                }
                Event::Progress { label, done, total } => {
                    self.progress = Some((label, done, total));
                }
                Event::ProfileChanged(changed) => self.profile_changed(changed),
                Event::Missing(list) => {
                    let names: Vec<String> = list
                        .iter()
                        .map(|id| id.package.name().to_string())
                        .collect();
                    let shown = names.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
                    let extra = names.len().saturating_sub(4);
                    let tail = if extra > 0 {
                        format!(" and {extra} more")
                    } else {
                        String::new()
                    };
                    self.toast(format!("Not on Thunderstore anymore: {shown}{tail}"), true);
                }
                Event::Pack(pack) => {
                    let name = pack.manifest.name.clone();
                    let pack = Some(pack);
                    self.dialog = Some(Dialog::Preview(Preview { pack, name }));
                }
                Event::Shared(code) => self.dialog = Some(Dialog::Share(ShareState::Code(code))),
                Event::ShareTooLarge => self.dialog = Some(Dialog::Share(ShareState::TooLarge)),
                Event::Launched => self.toast("Starting the game through Steam…", false),
                Event::Exported(path) => self.toast(format!("Saved {}", path.display()), false),
                Event::Sizes(sizes) => {
                    if let Some(view) = self.view.as_mut() {
                        view.sizes.extend(sizes);
                    }
                }
                Event::Failed(message) => {
                    self.pending_install.clear();
                    if let Some(Dialog::Share(ShareState::Working)) = self.dialog {
                        self.dialog = None;
                    }
                    if let Some(Dialog::Import(dialog)) = self.dialog.as_mut() {
                        dialog.loading = false;
                    }
                    self.toast(message, true);
                }
                Event::Idle(profile) => {
                    if let Some(done) = profile
                        .and_then(|dir| self.working.iter().position(|working| *working == dir))
                    {
                        self.working.swap_remove(done);
                    }
                    self.busy = self.busy.saturating_sub(1);
                    if self.busy == 0 {
                        self.progress = None;
                    }
                }
            }
        }
    }

    fn profile_changed(&mut self, changed: Profile) {
        let mut select_new = false;
        let paths = &self.paths;
        let view = self
            .view
            .as_mut()
            .filter(|view| profile::belongs_to(paths, &view.game.slug, &changed.dir));
        if let Some(view) = view {
            match view
                .profiles
                .iter()
                .position(|profile| profile.dir == changed.dir)
            {
                Some(index) => view.profiles[index] = changed.clone(),
                None => {
                    view.profiles.push(changed.clone());
                    select_new = true;
                }
            }
        }
        self.submit(Job::Measure(vec![changed.dir.clone()]));
        self.pending_install
            .retain(|package| changed.has(package).is_none());
        if select_new {
            if let Some(view) = self.view.as_ref() {
                let index = view.profiles.len() - 1;
                self.select_profile(index);
            }
        } else {
            self.refresh_derived();
        }
    }

    fn handle_files(&mut self) {
        while let Ok(choice) = self.file_receiver.try_recv() {
            match choice {
                FileChoice::Open(path) => {
                    self.submit(Job::ReadFile(path));
                }
                FileChoice::Save(path) => {
                    let Some(view) = self.view.as_ref() else {
                        continue;
                    };
                    let job = Job::Export {
                        profile: view.profile().dir.clone(),
                        slug: view.game.slug.clone(),
                        dest: path,
                    };
                    self.submit(job);
                }
            }
        }
    }

    fn update_theme(&mut self) {
        let wanted = match (&self.screen, &self.view) {
            (Screen::Game, Some(view)) => self
                .palettes
                .get(&view.game.slug)
                .copied()
                .unwrap_or_default(),
            (Screen::Settings, Some(view)) => self
                .palettes
                .get(&view.game.slug)
                .copied()
                .unwrap_or_default(),
            _ => Palette::default(),
        };
        let neutral = self.screen == Screen::Games || self.settings.plain_theme;
        if wanted != self.palette || neutral != self.neutral {
            self.palette = wanted;
            self.neutral = neutral;
            self.theme = Theme::for_game(wanted, !neutral);
            theme::apply(&self.ctx, &self.theme);
        }
        let Some(view) = self.view.as_ref() else {
            return;
        };
        let Some(hero) = view.game.hero.clone() else {
            return;
        };
        let slug = view.game.slug.clone();
        if let Some(found) = self.images.palette(&hero) {
            if self.palettes.get(&slug) != Some(&found) {
                self.palettes.insert(slug, found);
                save_palettes(&self.paths, &self.palettes);
            }
        }
    }

    pub fn run_browse_query(&mut self) {
        let catalog = self.catalog();
        let Some(view) = self.view.as_mut() else {
            return;
        };
        if !view.browse.dirty {
            return;
        }
        view.browse.dirty = false;
        view.browse.results = match &catalog {
            Some(catalog) => catalog.search(&view.browse.query),
            None => Vec::new(),
        };
    }

    fn expire_toasts(&mut self) {
        let now = self.ctx.input(|input| input.time);
        self.toasts
            .retain(|toast| toast.error || now - toast.born < 5.0);
        if self.toasts.iter().any(|toast| !toast.error) {
            self.ctx.request_repaint_after_secs(0.5);
        }
    }
}

impl EframeApp for App {
    fn clear_color(&self, _visuals: &Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn logic(&mut self, _ctx: &Context, _frame: &mut Frame) {
        self.handle_events();
        self.handle_files();
        self.expire_toasts();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        self.images.begin_frame(ui.ctx());
        self.update_theme();
        let window = ui.max_rect();
        self.corner = corner_radius(is_maximized(ui.ctx()));
        let rounding = CornerRadius::same(self.corner);
        ui.painter().rect_filled(window, rounding, self.theme.bg);
        let full = Rect::from_min_max(pos2(window.left(), window.top() + TITLE_HEIGHT), window.max);
        match self.screen {
            Screen::Games => self.games_screen(ui, full),
            Screen::Game => self.game_screen(ui, full),
            Screen::Settings => self.settings_screen(ui, full),
        }
        self.status_overlay(ui, full);
        if self.dialog.is_some() {
            ui.painter()
                .rect_filled(window, rounding, Color32::from_black_alpha(100));
        }
        self.dialogs(ui.ctx());
        self.window_frame(ui.ctx(), window);
    }
}

fn palette_file(paths: &Paths) -> PathBuf {
    paths.cache.join("palettes.json")
}

fn load_palettes(paths: &Paths) -> HashMap<String, Palette> {
    let Ok(bytes) = fs::read(palette_file(paths)) else {
        return HashMap::new();
    };
    let stored: HashMap<String, [[u8; 3]; 3]> = serde_json::from_slice(&bytes).unwrap_or_default();
    stored
        .into_iter()
        .map(|(slug, [accent, accent2, tint])| {
            (
                slug,
                Palette {
                    accent,
                    accent2,
                    tint,
                },
            )
        })
        .collect()
}

fn save_palettes(paths: &Paths, palettes: &HashMap<String, Palette>) {
    let stored: HashMap<&String, [[u8; 3]; 3]> = palettes
        .iter()
        .map(|(slug, palette)| (slug, [palette.accent, palette.accent2, palette.tint]))
        .collect();
    if let Ok(bytes) = serde_json::to_vec(&stored) {
        let _ = write_atomic(&palette_file(paths), &bytes);
    }
}

pub fn sort_label(sort: Sort) -> &'static str {
    match sort {
        Sort::Downloads => "Popular",
        Sort::Newest => "New",
        Sort::Updated => "Updated",
        Sort::Rating => "Top rated",
    }
}
