use std::sync::Arc;

use anyhow::{anyhow, Result};
use directories::BaseDirs;
use squall::net::WebHttp;
use squall::paths::Paths;
use squall::ui::{self, Env};

fn main() -> Result<()> {
    let paths = Paths::system()?;
    let dirs = BaseDirs::new().ok_or_else(|| anyhow!("could not find the home folder"))?;
    let env = Env {
        home: dirs.home_dir().to_path_buf(),
        config_home: dirs.config_dir().to_path_buf(),
    };
    ui::run(paths, Arc::new(WebHttp::new()), env).map_err(|error| anyhow!("{error}"))
}
