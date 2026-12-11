#![allow(deprecated)]
mod app;
mod browse;
pub mod chrome;
mod config_view;
mod dialogs;
mod game_view;
mod games;
pub mod images;
pub mod kit;
mod settings_view;
pub mod theme;

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{vec2, ViewportBuilder};
use eframe::icon_data::from_png_bytes;
use eframe::{run_native, NativeOptions};

use crate::net::Http;
use crate::paths::Paths;

pub struct Env {
    pub home: PathBuf,
    pub config_home: PathBuf,
}

const ICON: &[u8] = include_bytes!("../../assets/logo.png");

pub fn run(paths: Paths, http: Arc<dyn Http>, env: Env) -> eframe::Result {
    let icon = from_png_bytes(ICON).unwrap_or_default();
    let options = NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(icon)
            .with_title("squall")
            .with_app_id("squall")
            .with_decorations(false)
            .with_transparent(true)
            .with_inner_size(vec2(1120.0, 780.0))
            .with_min_inner_size(vec2(720.0, 520.0)),
        ..Default::default()
    };
    run_native(
        "squall",
        options,
        Box::new(move |creation| {
            Ok(Box::new(app::App::new(
                creation.egui_ctx.clone(),
                paths,
                http,
                env,
            )))
        }),
    )
}
