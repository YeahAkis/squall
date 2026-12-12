use std::fs;

use eframe::egui::{
    pos2, vec2, Align2, CornerRadius, Id, OpenUrl, Rect, ScrollArea, Sense, Stroke, Ui, UiBuilder,
};

use crate::launch::{install_wrapper, wrapper_line};

use super::app::{App, Screen};
use super::kit::{button_at, draw_chevron_left, fit, switch_at, ButtonKind};
use super::theme::{extrabold, monospace, regular, semibold};

impl App {
    pub fn settings_screen(&mut self, ui: &mut Ui, full: Rect) {
        let t = self.theme;
        let header = Rect::from_min_size(full.min, vec2(full.width(), 64.0));
        let back = Rect::from_min_size(
            pos2(full.left() + 16.0, header.center().y - 15.0),
            vec2(90.0, 30.0),
        );
        let response = ui.interact(back, Id::new("settings-back"), Sense::click());
        let color = if response.hovered() { t.text } else { t.dim };
        draw_chevron_left(
            ui.painter(),
            pos2(back.left() + 12.0, back.center().y),
            color,
        );
        ui.painter().text(
            pos2(back.left() + 28.0, back.center().y),
            Align2::LEFT_CENTER,
            "Back",
            semibold(13.0),
            color,
        );
        if response.clicked() {
            self.screen = if self.view.is_some() {
                Screen::Game
            } else {
                Screen::Games
            };
        }
        ui.painter().text(
            pos2(header.center().x, header.center().y),
            Align2::CENTER_CENTER,
            "Settings",
            extrabold(18.0),
            t.text,
        );
        ui.painter().line_segment(
            [header.left_bottom(), header.right_bottom()],
            Stroke::new(1.0, t.line),
        );

        let body = Rect::from_min_max(pos2(full.left(), header.bottom() + 1.0), full.max);
        let mut child = ui.new_child(UiBuilder::new().max_rect(body));
        ScrollArea::vertical()
            .id_salt("settings")
            .auto_shrink([false, false])
            .show(&mut child, |ui| self.settings_body(ui, body));
    }

    fn settings_body(&mut self, ui: &mut Ui, body: Rect) {
        let t = self.theme;
        let width = 620.0_f32.min(body.width() - 48.0);
        let left = body.center().x - width / 2.0;
        let top = ui.cursor().top();
        let mut y = top + 27.0;

        ui.painter().text(
            pos2(left, y),
            Align2::LEFT_CENTER,
            "APPEARANCE",
            semibold(11.5),
            t.accent_text,
        );
        y += 22.0;
        let row = Rect::from_min_size(pos2(left, y), vec2(width, 56.0));
        ui.painter().rect_filled(row, CornerRadius::same(8), t.card);
        ui.painter().text(
            pos2(row.left() + 16.0, row.center().y - 8.0),
            Align2::LEFT_CENTER,
            "Match the game banner",
            semibold(13.5),
            t.text,
        );
        ui.painter().text(
            pos2(row.left() + 16.0, row.center().y + 10.0),
            Align2::LEFT_CENTER,
            "Color each game's page using its banner art.",
            regular(12.0),
            t.dim,
        );
        let matching = !self.settings.plain_theme;
        let switch =
            Rect::from_center_size(pos2(row.right() - 36.0, row.center().y), vec2(36.0, 20.0));
        if switch_at(ui, Id::new("setting-banner"), switch, matching, &t).clicked() {
            self.settings.plain_theme = matching;
            self.save_settings();
        }
        y += 78.0;

        ui.painter().text(
            pos2(left, y),
            Align2::LEFT_CENTER,
            "MOD LIST",
            semibold(11.5),
            t.accent_text,
        );
        y += 22.0;
        let mut changed = false;
        for (label, hint, index) in [
            (
                "Show adult content",
                "Include mods marked NSFW when browsing.",
                0,
            ),
            (
                "Show deprecated mods",
                "Include mods their authors have retired.",
                1,
            ),
        ] {
            let row = Rect::from_min_size(pos2(left, y), vec2(width, 56.0));
            ui.painter().rect_filled(row, CornerRadius::same(8), t.card);
            ui.painter().text(
                pos2(row.left() + 16.0, row.center().y - 8.0),
                Align2::LEFT_CENTER,
                label,
                semibold(13.5),
                t.text,
            );
            ui.painter().text(
                pos2(row.left() + 16.0, row.center().y + 10.0),
                Align2::LEFT_CENTER,
                hint,
                regular(12.0),
                t.dim,
            );
            let on = if index == 0 {
                self.settings.show_nsfw
            } else {
                self.settings.show_deprecated
            };
            let switch =
                Rect::from_center_size(pos2(row.right() - 36.0, row.center().y), vec2(36.0, 20.0));
            if switch_at(ui, Id::new(("setting", index)), switch, on, &t).clicked() {
                if index == 0 {
                    self.settings.show_nsfw = !on;
                } else {
                    self.settings.show_deprecated = !on;
                }
                changed = true;
            }
            y += 64.0;
        }
        if changed {
            let _ = self.settings.save(&self.paths);
            self.refresh_derived();
        }

        y += 14.0;
        ui.painter().text(
            pos2(left, y),
            Align2::LEFT_CENTER,
            "FILES",
            semibold(11.5),
            t.accent_text,
        );
        y += 22.0;
        let row = Rect::from_min_size(pos2(left, y), vec2(width, 56.0));
        ui.painter().rect_filled(row, CornerRadius::same(8), t.card);
        ui.painter().text(
            pos2(row.left() + 16.0, row.center().y - 8.0),
            Align2::LEFT_CENTER,
            "Profiles and settings",
            semibold(13.5),
            t.text,
        );
        let folder = self.paths.data.display().to_string();
        let shown = fit(ui.painter(), &folder, &regular(12.0), width - 150.0);
        ui.painter().text(
            pos2(row.left() + 16.0, row.center().y + 10.0),
            Align2::LEFT_CENTER,
            shown,
            regular(12.0),
            t.dim,
        );
        let open =
            Rect::from_center_size(pos2(row.right() - 56.0, row.center().y), vec2(88.0, 30.0));
        if button_at(
            ui,
            Id::new("open-data"),
            open,
            &t,
            "Open folder",
            ButtonKind::Ghost,
            true,
        )
        .clicked()
        {
            let _ = fs::create_dir_all(&self.paths.data);
            ui.ctx()
                .open_url(OpenUrl::same_tab(format!("file://{}", folder)));
        }
        y += 64.0;
        let row = Rect::from_min_size(pos2(left, y), vec2(width, 56.0));
        ui.painter().rect_filled(row, CornerRadius::same(8), t.card);
        ui.painter().text(
            pos2(row.left() + 16.0, row.center().y - 8.0),
            Align2::LEFT_CENTER,
            "Downloaded mods and pictures",
            semibold(13.5),
            t.text,
        );
        ui.painter().text(
            pos2(row.left() + 16.0, row.center().y + 10.0),
            Align2::LEFT_CENTER,
            "Safe to clear. Mods are downloaded again when needed.",
            regular(12.0),
            t.dim,
        );
        let clear =
            Rect::from_center_size(pos2(row.right() - 56.0, row.center().y), vec2(88.0, 30.0));
        if button_at(
            ui,
            Id::new("clear-cache"),
            clear,
            &t,
            "Clear cache",
            ButtonKind::Ghost,
            true,
        )
        .clicked()
        {
            let _ = fs::remove_dir_all(self.paths.cache.join("packages"));
            let _ = fs::remove_dir_all(self.paths.cache.join("images"));
            let _ = fs::remove_dir_all(self.paths.cache.join("catalog"));
            self.toast("Cleared the download cache.", false);
        }
        y += 78.0;

        ui.painter().text(
            pos2(left, y),
            Align2::LEFT_CENTER,
            "LINUX-NATIVE GAMES",
            semibold(11.5),
            t.accent_text,
        );
        y += 22.0;
        let row = Rect::from_min_size(pos2(left, y), vec2(width, 112.0));
        ui.painter().rect_filled(row, CornerRadius::same(8), t.card);
        let note = "Games that run natively (not through Proton) need this Steam launch option, set once in the game's Properties.";
        let galley = ui
            .painter()
            .layout(note.to_string(), regular(12.0), t.dim, width - 32.0);
        ui.painter()
            .galley(pos2(row.left() + 16.0, row.top() + 14.0), galley, t.dim);
        let line = wrapper_line(&self.paths);
        let field = Rect::from_min_size(
            pos2(row.left() + 16.0, row.bottom() - 46.0),
            vec2(width - 32.0 - 84.0, 32.0),
        );
        ui.painter().rect_filled(field, CornerRadius::same(6), t.bg);
        let shown = fit(ui.painter(), &line, &monospace(12.0), field.width() - 20.0);
        ui.painter().text(
            pos2(field.left() + 10.0, field.center().y),
            Align2::LEFT_CENTER,
            shown,
            monospace(12.0),
            t.text,
        );
        let copy = Rect::from_min_size(pos2(field.right() + 8.0, field.top()), vec2(76.0, 32.0));
        if button_at(
            ui,
            Id::new("copy-wrapper"),
            copy,
            &t,
            "Copy",
            ButtonKind::Ghost,
            true,
        )
        .clicked()
        {
            match install_wrapper(&self.paths) {
                Ok(_) => {
                    ui.ctx().copy_text(line);
                    self.toast(
                        "Copied. Paste it into the game's Steam launch options.",
                        false,
                    );
                }
                Err(error) => self.toast(format!("Could not set up the launcher: {error:#}"), true),
            }
        }
        y += 140.0;
        let about = format!("squall {}", env!("CARGO_PKG_VERSION"));
        ui.painter().text(
            pos2(left, y),
            Align2::LEFT_CENTER,
            about,
            regular(12.0),
            t.faint,
        );
        let used = Rect::from_min_max(pos2(left, top), pos2(left + width, y + 24.0));
        ui.allocate_rect(used, Sense::hover());
    }
}
