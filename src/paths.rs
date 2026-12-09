use std::path::{Path, PathBuf};

use anyhow::{anyhow, Result};
use directories::ProjectDirs;

#[derive(Debug, Clone)]
pub struct Paths {
    pub data: PathBuf,
    pub cache: PathBuf,
}

impl Paths {
    pub fn system() -> Result<Paths> {
        let dirs = ProjectDirs::from("", "", "squall")
            .ok_or_else(|| anyhow!("could not find the home folder"))?;
        Ok(Paths {
            data: dirs.data_dir().to_path_buf(),
            cache: dirs.cache_dir().to_path_buf(),
        })
    }

    pub fn under(root: &Path) -> Paths {
        Paths {
            data: root.join("data"),
            cache: root.join("cache"),
        }
    }
}
