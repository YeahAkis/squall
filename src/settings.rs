use std::collections::HashMap;
use std::fs;

use anyhow::Result;
use serde::{Deserialize, Serialize};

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
}
