use eframe::egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Id, Rect, ScrollArea, Sense, Stroke,
    StrokeKind, Ui,
};

use crate::jobs::Job;

use super::app::App;
use super::kit::{
    button_at, chip_at, draw_texture, fit, search_field, spinner, text_width, ButtonKind,
};
use super::theme::{extrabold, regular, semibold};

const GAP: f32 = 16.0;
const PAD: f32 = 28.0;

impl App {
    pub fn games_screen(&mut self, ui: &mut Ui, full: Rect) {
        let t = self.theme;
        let header = Rect::from_min_size(full.min, vec2(full.width(), 72.0));
        ui.painter().text(
            pos2(PAD, header.center().y),
            Align2::LEFT_CENTER,
            "squall",
            extrabold(22.0),
            t.text,
        );
        ui.painter().text(
            pos2(PAD + 92.0, header.center().y + 2.0),
            Align2::LEFT_CENTER,
            "Pick a game to mod",
            regular(13.0),
            t.faint,
        );
        let search = Rect::from_min_size(
            pos2(full.right() - PAD - 280.0, header.center().y - 17.0),
            vec2(280.0, 34.0),
        );
        search_field(ui, &t, search, &mut self.games_filter, "Search games");
        ui.painter().line_segment(
            [
                pos2(full.left(), header.bottom()),
                pos2(full.right(), header.bottom()),
            ],
            Stroke::new(1.0, t.line),
        );

        let body = Rect::from_min_max(pos2(full.left(), header.bottom() + 8.0), full.max);
        if self.games.is_empty() {
            self.games_empty(ui, body);
            return;
        }
        let filter = self.games_filter.to_lowercase();
        let games: Vec<_> = self
            .games
            .iter()
            .filter(|game| filter.is_empty() || game.name.to_lowercase().contains(&filter))
            .cloned()
            .collect();
        let inner_width = body.width() - PAD * 2.0;
        let columns = (((inner_width + GAP) / (290.0 + GAP)).floor() as usize).max(1);
        let card_width = (inner_width - GAP * (columns as f32 - 1.0)) / columns as f32;
        let card_height = (card_width * 0.44).clamp(110.0, 150.0);
        let rows = games.len().div_ceil(columns);
        let mut opened = None;
        let mut pinned = None;
        let mut defaulted = None;
        let mut child = ui.new_child(eframe::egui::UiBuilder::new().max_rect(body));
        ScrollArea::vertical()
            .id_salt("games")
            .auto_shrink([false, false])
            .show_rows(&mut child, card_height, rows, |ui, range| {
                ui.spacing_mut().item_spacing.y = GAP;
                for row in range {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(body.width(), card_height), Sense::hover());
                    for column in 0..columns {
                        let Some(game) = games.get(row * columns + column) else {
                            break;
                        };
                        let card = Rect::from_min_size(
                            pos2(
                                rect.left() + PAD + column as f32 * (card_width + GAP),
                                rect.top(),
                            ),
                            vec2(card_width, card_height),
                        );
                        let installed = self.installed_games.contains(&game.steam_id);
                        let response = ui
                            .interact(card, Id::new(("game", &game.slug)), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let painter = ui.painter();
                        painter.rect_filled(card, CornerRadius::same(8), t.card);
                        if let Some(url) = &game.hero {
                            if let Some(texture) = self.images.get(url, 640) {
                                let tint = if installed {
                                    Color32::from_gray(150)
                                } else {
                                    Color32::from_gray(80)
                                };
                                draw_texture(painter, &texture, card, 8, tint);
                            }
                        }
                        painter.rect_filled(
                            Rect::from_min_max(pos2(card.left(), card.bottom() - 46.0), card.max),
                            CornerRadius {
                                nw: 0,
                                ne: 0,
                                sw: 8,
                                se: 8,
                            },
                            Color32::from_black_alpha(150),
                        );
                        let name = fit(painter, &game.name, &semibold(15.0), card_width - 28.0);
                        painter.text(
                            pos2(card.left() + 14.0, card.bottom() - 28.0),
                            Align2::LEFT_CENTER,
                            name,
                            semibold(15.0),
                            Color32::WHITE,
                        );
                        let status = if installed {
                            "In your Steam library"
                        } else if game.steam_id == 0 {
                            "Not on Steam"
                        } else {
                            "Not installed"
                        };
                        painter.text(
                            pos2(card.left() + 14.0, card.bottom() - 12.0),
                            Align2::LEFT_CENTER,
                            status,
                            regular(11.0),
                            if installed {
                                t.accent_text
                            } else {
                                Color32::from_gray(170)
                            },
                        );
                        let hovered = ui.rect_contains_pointer(card);
                        if hovered {
                            painter.rect_stroke(
                                card,
                                CornerRadius::same(8),
                                Stroke::new(2.0, t.accent),
                                StrokeKind::Inside,
                            );
                        }
                        if response.clicked() {
                            opened = Some(game.clone());
                        }
                        let is_pinned = self.settings.is_pinned(&game.slug);
                        let is_default = self.settings.is_default_game(&game.slug);
                        let mut right = card.right() - 8.0;
                        for (key, active, label, hint, action) in [
                            (
                                "pin",
                                is_pinned,
                                if is_pinned { "Pinned" } else { "Pin" },
                                if is_pinned {
                                    "Unpin"
                                } else {
                                    "Keep at the top of the list"
                                },
                                &mut pinned,
                            ),
                            (
                                "default",
                                is_default,
                                if is_default { "Default" } else { "Set default" },
                                if is_default {
                                    "Stop opening this game when squall starts"
                                } else {
                                    "Open this game when squall starts"
                                },
                                &mut defaulted,
                            ),
                        ] {
                            if !hovered && !active {
                                continue;
                            }
                            let width = text_width(ui.painter(), label, &semibold(11.5)) + 18.0;
                            let chip = Rect::from_min_size(
                                pos2(right - width, card.top() + 8.0),
                                vec2(width, 22.0),
                            );
                            right = chip.left() - 6.0;
                            let id = Id::new(("game-chip", key, &game.slug));
                            if chip_at(ui, id, chip, &t, label, active)
                                .on_hover_text(hint)
                                .clicked()
                            {
                                *action = Some(game.slug.clone());
                            }
                        }
                    }
                }
            });
        if let Some(slug) = pinned {
            self.toggle_pin(&slug);
        }
        if let Some(slug) = defaulted {
            self.toggle_default_game(&slug);
        }
        if let Some(game) = opened {
            self.open_game(game);
        }
    }

    fn games_empty(&mut self, ui: &mut Ui, body: Rect) {
        let t = self.theme;
        let center = body.center();
        if self.games_loading {
            spinner(ui, pos2(center.x, center.y - 14.0), 10.0, t.accent);
            ui.painter().text(
                pos2(center.x, center.y + 20.0),
                Align2::CENTER_CENTER,
                "Loading games…",
                regular(13.0),
                t.dim,
            );
            return;
        }
        ui.painter().text(
            pos2(center.x, center.y - 20.0),
            Align2::CENTER_CENTER,
            "Could not load the game list",
            semibold(16.0),
            t.text,
        );
        ui.painter().text(
            pos2(center.x, center.y + 4.0),
            Align2::CENTER_CENTER,
            "Check your internet connection and try again.",
            regular(13.0),
            t.dim,
        );
        let button = Rect::from_center_size(pos2(center.x, center.y + 44.0), vec2(110.0, 34.0));
        if button_at(
            ui,
            Id::new("retry-games"),
            button,
            &t,
            "Try again",
            ButtonKind::Primary,
            true,
        )
        .clicked()
        {
            self.games_loading = true;
            self.submit(Job::LoadGames);
        }
    }
}
