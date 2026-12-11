use std::collections::{HashMap, HashSet};
use std::fs;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::ecosystem::Game;
use crate::fsutil::write_atomic;
use crate::paths::Paths;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub show_nsfw: bool,
    #[serde(default)]
    pub show_deprecated: bool,
    #[serde(default)]
    pub last_profile: HashMap<String, String>,
    #[serde(default)]
    pub pinned: Vec<String>,
    #[serde(default)]
    pub default_game: Option<String>,
    #[serde(default)]
    pub plain_theme: bool,
}

impl Settings {
    pub fn load(paths: &Paths) -> Settings {
        fs::read(paths.data.join("settings.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        write_atomic(
            &paths.data.join("settings.json"),
            &serde_json::to_vec_pretty(self)?,
        )
    }

    pub fn is_pinned(&self, slug: &str) -> bool {
        self.pinned.iter().any(|pinned| pinned == slug)
    }

    pub fn toggle_pin(&mut self, slug: &str) {
        if self.is_pinned(slug) {
            self.pinned.retain(|pinned| pinned != slug);
        } else {
            self.pinned.push(slug.to_string());
        }
    }

    pub fn is_default_game(&self, slug: &str) -> bool {
        self.default_game.as_deref() == Some(slug)
    }

    pub fn toggle_default(&mut self, slug: &str) {
        self.default_game = (!self.is_default_game(slug)).then(|| slug.to_string());
    }

    pub fn order(&self, games: &mut [Game], installed: &HashSet<u32>) {
        games.sort_by_cached_key(|game| {
            (
                !self.is_pinned(&game.slug),
                !installed.contains(&game.steam_id),
                game.name.to_lowercase(),
            )
        });
    }
}
