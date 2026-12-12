use std::sync::Arc;

use eframe::egui::{
    pos2, vec2, Align2, Color32, ComboBox, CornerRadius, CursorIcon, Id, Label, OpenUrl, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder,
};

use crate::catalog::{icon_url, Catalog};
use crate::deps::dependents;
use crate::ecosystem::Game;
use crate::fsutil::{format_count, format_size};
use crate::ident::{PackageId, VersionId};
use crate::interchange::find_r2modman;
use crate::jobs::Job;
use crate::layout::{can_collapse_hero, columns, HERO_COMPACT, HERO_FULL};
use crate::profile::{InstalledMod, Profile};

use super::app::{App, Dialog, ImportDialog, Screen, ShareState, Tab};
use super::kit::{
    button_at, draw_chevron_left, draw_close_icon, draw_plus, draw_texture, fit, icon_placeholder,
    search_field, switch_at, tab_at, text_width, ButtonKind,
};
use super::theme::{extrabold, regular, semibold};

pub const ROW_HEIGHT: f32 = 56.0;
pub const ROW_GAP: f32 = 6.0;
pub const PAD: f32 = 24.0;
const PROFILE_ROW: f32 = 40.0;
const SECTION_ROW: f32 = 46.0;
const PANEL_WIDTH: f32 = 360.0;

pub enum Act {
    Back,
    Settings,
    Play(bool),
    Select(usize),
    NewProfile,
    Rename(usize),
    Delete(usize),
    Import,
    Share,
    Tab(Tab),
    Pick(Option<PackageId>),
    Toggle(PackageId, bool),
    Install(VersionId),
    Remove(PackageId),
    UpdateAll,
    RetrySync,
}

fn lerp(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}

impl App {
    pub fn game_screen(&mut self, ui: &mut Ui, full: Rect) {
        let Some(view) = self.view.as_ref() else {
            self.screen = Screen::Games;
            return;
        };
        let game = view.game.clone();
        let profile = view.profile().clone();
        let size = view.sizes.get(&profile.dir).copied().unwrap_or(0);
        let tab = view.tab;
        let selected = view.selected.clone();
        let collapsed = view.collapsed;
        let update_count = view.updates.len();
        let catalog = self.catalog();
        let mut acts: Vec<Act> = Vec::new();

        let target = if collapsed { HERO_COMPACT } else { HERO_FULL };
        let hero_height = ui
            .ctx()
            .animate_value_with_time(Id::new("hero-height"), target, 0.16);
        let hero = Rect::from_min_size(full.min, vec2(full.width(), hero_height));
        self.draw_hero(ui, hero, &game, &profile, size, &mut acts);

        let profiles_row = Rect::from_min_size(
            pos2(full.left(), hero.bottom()),
            vec2(full.width(), PROFILE_ROW),
        );
        self.draw_profiles(ui, profiles_row, &mut acts);
        let section_row = Rect::from_min_size(
            pos2(full.left(), profiles_row.bottom()),
            vec2(full.width(), SECTION_ROW),
        );
        self.draw_sections(ui, section_row, tab, update_count, &mut acts);

        let content = Rect::from_min_max(pos2(full.left(), section_row.bottom() + 8.0), full.max);
        let panel_open = selected.is_some() && tab != Tab::Config;
        let (list_rect, panel_rect) = if panel_open {
            let split = (content.right() - PANEL_WIDTH).max(content.left() + 320.0);
            (
                Rect::from_min_max(content.min, pos2(split, content.max.y)),
                Some(Rect::from_min_max(pos2(split, content.min.y), content.max)),
            )
        } else {
            (content, None)
        };

        let measured = match tab {
            Tab::Mods => Some(self.draw_mods(
                ui,
                list_rect,
                &profile,
                catalog.clone(),
                selected.as_ref(),
                &mut acts,
            )),
            Tab::Browse => Some(self.draw_browse(
                ui,
                list_rect,
                &profile,
                catalog.clone(),
                selected.as_ref(),
                &mut acts,
            )),
            Tab::Config => {
                self.draw_config(ui, content, &mut acts);
                None
            }
        };
        if let (Some(panel), Some(id)) = (panel_rect, selected.as_ref()) {
            self.draw_detail(ui, panel, id, &profile, catalog, &mut acts);
        }

        if let Some((offset, content_height)) = measured {
            let compact_viewport = list_rect.height() + (hero_height - HERO_COMPACT);
            let allowed = can_collapse_hero(content_height, compact_viewport);
            if let Some(view) = self.view.as_mut() {
                if !allowed {
                    view.collapsed = false;
                } else if offset > 24.0 {
                    view.collapsed = true;
                } else if offset <= 1.0 {
                    view.collapsed = false;
                }
            }
        } else if let Some(view) = self.view.as_mut() {
            view.collapsed = false;
        }
        for act in acts {
            self.apply(act);
        }
    }

    fn draw_hero(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        game: &Game,
        profile: &Profile,
        size: u64,
        acts: &mut Vec<Act>,
    ) {
        let t = self.theme;
        let progress =
            ((rect.height() - HERO_COMPACT) / (HERO_FULL - HERO_COMPACT)).clamp(0.0, 1.0);
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 0.0, t.card);
        if let Some(url) = &game.hero {
            if let Some(texture) = self.images.get_with_palette(url, 1400) {
                draw_texture(&painter, &texture, rect, 0, Color32::from_gray(200));
            }
        }
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(80));
        let band = lerp(HERO_COMPACT, 84.0, progress).min(rect.height());
        painter.rect_filled(
            Rect::from_min_max(pos2(rect.left(), rect.bottom() - band), rect.max),
            0.0,
            Color32::from_black_alpha(150),
        );

        let center_y = lerp(rect.bottom() - 28.0, rect.bottom() - 46.0, progress);
        let back_alpha = progress;
        let full_back = Rect::from_min_size(
            pos2(rect.left() + 16.0, rect.top() + 12.0),
            vec2(120.0, 28.0),
        );
        let compact_back =
            Rect::from_center_size(pos2(rect.left() + 32.0, center_y), vec2(36.0, 36.0));
        let back_rect = if progress > 0.5 {
            full_back
        } else {
            compact_back
        };
        let back = ui
            .interact(back_rect, Id::new("hero-back"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let back_color = if back.hovered() {
            Color32::WHITE
        } else {
            Color32::from_gray(210)
        };
        if progress > 0.5 {
            draw_chevron_left(
                &painter,
                pos2(full_back.left() + 10.0, full_back.center().y),
                back_color.gamma_multiply(back_alpha),
            );
            painter.text(
                pos2(full_back.left() + 24.0, full_back.center().y),
                Align2::LEFT_CENTER,
                "All games",
                semibold(12.5),
                back_color.gamma_multiply(back_alpha),
            );
        } else {
            draw_chevron_left(
                &painter,
                compact_back.center(),
                back_color.gamma_multiply(1.0 - back_alpha),
            );
        }
        if back.clicked() {
            acts.push(Act::Back);
        }

        let title_size = lerp(18.0, 34.0, progress);
        let title_x = lerp(60.0, 28.0, progress);
        let title = game.name.to_uppercase();
        let title_font = extrabold(title_size);
        let title_width = text_width(&painter, &title, &title_font);
        let available = (rect.width() - 340.0 - title_x).max(120.0);
        let shown_title = fit(&painter, &title, &title_font, available);
        painter.text(
            pos2(rect.left() + title_x, center_y),
            Align2::LEFT_CENTER,
            &shown_title,
            title_font,
            Color32::WHITE,
        );
        let mods = profile.mods.len();
        let subtitle = format!(
            "{} · {} {} · {}",
            profile.name,
            mods,
            if mods == 1 { "mod" } else { "mods" },
            format_size(size)
        );
        let (subtitle_pos, subtitle_color) = if progress > 0.5 {
            (
                pos2(rect.left() + title_x, center_y + title_size * 0.5 + 12.0),
                Color32::from_gray(205),
            )
        } else {
            (
                pos2(
                    rect.left() + title_x + title_width.min(available) + 14.0,
                    center_y,
                ),
                Color32::from_gray(180),
            )
        };
        if progress > 0.5 || rect.width() > 760.0 {
            painter.text(
                subtitle_pos,
                Align2::LEFT_CENTER,
                subtitle,
                regular(12.5),
                subtitle_color,
            );
        }

        let play_size = vec2(lerp(104.0, 150.0, progress), lerp(36.0, 48.0, progress));
        let play = Rect::from_center_size(
            pos2(rect.right() - 28.0 - play_size.x / 2.0, center_y),
            play_size,
        );
        let installed = self.installed_games.contains(&game.steam_id);
        if button_at(
            ui,
            Id::new("hero-play"),
            play,
            &t,
            "PLAY",
            ButtonKind::Primary,
            true,
        )
        .on_hover_text(if installed {
            "Start the game with this profile's mods"
        } else {
            "The game is not installed in Steam"
        })
        .clicked()
        {
            acts.push(Act::Play(true));
        }
        let vanilla = Rect::from_center_size(
            pos2(play.left() - 10.0 - 42.0, center_y),
            vec2(84.0, (play_size.y - 12.0).max(28.0)),
        );
        let vanilla_response = ui
            .interact(vanilla, Id::new("hero-vanilla"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Start the game without mods");
        let hovered = vanilla_response.hovered();
        painter.rect_filled(
            vanilla,
            CornerRadius::same(6),
            Color32::from_black_alpha(if hovered { 150 } else { 100 }),
        );
        painter.rect_stroke(
            vanilla,
            CornerRadius::same(6),
            Stroke::new(1.0, Color32::from_white_alpha(60)),
            StrokeKind::Inside,
        );
        painter.text(
            vanilla.center(),
            Align2::CENTER_CENTER,
            "Vanilla",
            semibold(12.5),
            Color32::WHITE,
        );
        if vanilla_response.clicked() {
            acts.push(Act::Play(false));
        }

        let settings_rect = if progress > 0.5 {
            Rect::from_min_size(
                pos2(rect.right() - 100.0, rect.top() + 12.0),
                vec2(84.0, 28.0),
            )
        } else {
            Rect::from_center_size(pos2(vanilla.left() - 54.0, center_y), vec2(84.0, 28.0))
        };
        let settings = ui
            .interact(settings_rect, Id::new("hero-settings"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let settings_color = if settings.hovered() {
            Color32::WHITE
        } else {
            Color32::from_gray(205)
        };
        painter.text(
            settings_rect.center(),
            Align2::CENTER_CENTER,
            "Settings",
            semibold(12.5),
            settings_color,
        );
        if settings.clicked() {
            acts.push(Act::Settings);
        }
    }

    fn draw_profiles(&mut self, ui: &mut Ui, row: Rect, acts: &mut Vec<Act>) {
        let t = self.theme;
        let Some(view) = self.view.as_ref() else {
            return;
        };
        let names: Vec<String> = view
            .profiles
            .iter()
            .map(|profile| profile.name.clone())
            .collect();
        let current = view.current;
        ui.painter().rect_filled(row, 0.0, t.panel);
        ui.painter().line_segment(
            [row.left_bottom(), row.right_bottom()],
            Stroke::new(1.0, t.line),
        );
        let mut x = row.left() + 14.0;
        for (index, name) in names.iter().enumerate() {
            let (rect, response) = tab_at(
                ui,
                Id::new(("profile-tab", index)),
                pos2(x, row.center().y - 1.0),
                name,
                index == current,
                &t,
                semibold(13.0),
                row.height() - 2.0,
            );
            x = rect.right() + 2.0;
            if response.clicked() {
                acts.push(Act::Select(index));
            }
            if response.double_clicked() {
                acts.push(Act::Rename(index));
            }
            response.context_menu(|ui| {
                if ui.button("Rename").clicked() {
                    acts.push(Act::Rename(index));
                    ui.close();
                }
                if ui.button("Delete").clicked() {
                    acts.push(Act::Delete(index));
                    ui.close();
                }
            });
        }
        let plus = Rect::from_center_size(pos2(x + 16.0, row.center().y), vec2(30.0, 30.0));
        let response = ui
            .interact(plus, Id::new("profile-new"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("New profile");
        let color = if response.hovered() { t.text } else { t.dim };
        draw_plus(ui.painter(), plus.center(), 5.0, color);
        if response.clicked() {
            acts.push(Act::NewProfile);
        }

        let share = Rect::from_center_size(
            pos2(row.right() - PAD - 35.0, row.center().y),
            vec2(70.0, 28.0),
        );
        if button_at(
            ui,
            Id::new("profile-share"),
            share,
            &t,
            "Share",
            ButtonKind::Subtle,
            true,
        )
        .clicked()
        {
            acts.push(Act::Share);
        }
        let import = Rect::from_center_size(
            pos2(share.left() - 6.0 - 80.0, row.center().y),
            vec2(160.0, 28.0),
        );
        if button_at(
            ui,
            Id::new("profile-import"),
            import,
            &t,
            "Import code or file",
            ButtonKind::Subtle,
            true,
        )
        .clicked()
        {
            acts.push(Act::Import);
        }
    }

    fn draw_sections(
        &mut self,
        ui: &mut Ui,
        row: Rect,
        tab: Tab,
        update_count: usize,
        acts: &mut Vec<Act>,
    ) {
        let t = self.theme;
        let mut x = row.left() + 10.0;
        for (index, (label, kind)) in [
            ("Mods", Tab::Mods),
            ("Browse", Tab::Browse),
            ("Config", Tab::Config),
        ]
        .into_iter()
        .enumerate()
        {
            let (rect, response) = tab_at(
                ui,
                Id::new(("section", index)),
                pos2(x, row.center().y),
                label,
                tab == kind,
                &t,
                semibold(15.0),
                row.height() - 8.0,
            );
            x = rect.right() + 2.0;
            if response.clicked() {
                acts.push(Act::Tab(kind));
            }
        }
        if update_count > 0 && tab == Tab::Mods {
            let label = format!("Update all ({update_count})");
            let width = text_width(ui.painter(), &label, &semibold(12.5)) + 28.0;
            let rect =
                Rect::from_min_size(pos2(x + 12.0, row.center().y - 14.0), vec2(width, 28.0));
            if button_at(
                ui,
                Id::new("update-all"),
                rect,
                &t,
                &label,
                ButtonKind::Primary,
                true,
            )
            .clicked()
            {
                acts.push(Act::UpdateAll);
            }
        }
        let search = Rect::from_min_size(
            pos2(row.right() - PAD - 260.0, row.center().y - 17.0),
            vec2(260.0, 34.0),
        );
        let hint = match tab {
            Tab::Mods => "Search installed mods",
            Tab::Browse => "Search Thunderstore",
            Tab::Config => "Search settings",
        };
        if let Some(view) = self.view.as_mut() {
            let changed = match tab {
                Tab::Mods => search_field(ui, &t, search, &mut view.filter, hint),
                Tab::Browse => search_field(ui, &t, search, &mut view.browse.query.text, hint),
                Tab::Config => search_field(ui, &t, search, &mut view.config.filter, hint),
            };
            if changed && tab == Tab::Browse {
                view.browse.dirty = true;
            }
        }
    }

    fn draw_mods(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        profile: &Profile,
        catalog: Option<Arc<Catalog>>,
        selected: Option<&PackageId>,
        acts: &mut Vec<Act>,
    ) -> (f32, f32) {
        let filter = self
            .view
            .as_ref()
            .map(|view| view.filter.to_lowercase())
            .unwrap_or_default();
        let updates: Vec<PackageId> = self
            .view
            .as_ref()
            .map(|view| {
                view.updates
                    .iter()
                    .map(|update| update.installed.package.clone())
                    .collect()
            })
            .unwrap_or_default();
        let mods: Vec<&InstalledMod> = profile
            .mods
            .iter()
            .filter(|installed| {
                filter.is_empty() || installed.id.package.0.to_lowercase().contains(&filter)
            })
            .collect();
        if mods.is_empty() {
            self.empty_mods(ui, rect, profile.mods.is_empty(), acts);
            return (0.0, 0.0);
        }
        let per_row = columns(rect.width());
        let rows = mods.len().div_ceil(per_row);
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
        child.spacing_mut().item_spacing.y = ROW_GAP;
        let output = ScrollArea::vertical()
            .id_salt("mods-scroll")
            .auto_shrink([false, false])
            .show_rows(&mut child, ROW_HEIGHT, rows, |ui, range| {
                for row in range {
                    let (strip, _) =
                        ui.allocate_exact_size(vec2(rect.width(), ROW_HEIGHT), Sense::hover());
                    let gap = 10.0;
                    let cell_width =
                        (strip.width() - PAD * 2.0 - gap * (per_row as f32 - 1.0)) / per_row as f32;
                    for column in 0..per_row {
                        let Some(installed) = mods.get(row * per_row + column) else {
                            break;
                        };
                        let cell = Rect::from_min_size(
                            pos2(
                                strip.left() + PAD + column as f32 * (cell_width + gap),
                                strip.top(),
                            ),
                            vec2(cell_width, ROW_HEIGHT),
                        );
                        let is_loader = self.loaders.contains_key(&installed.id.package);
                        let has_update = updates.contains(&installed.id.package);
                        let is_selected = selected == Some(&installed.id.package);
                        self.mod_cell(
                            ui,
                            cell,
                            installed,
                            is_loader,
                            has_update,
                            is_selected,
                            &catalog,
                            acts,
                        );
                    }
                }
            });
        (output.state.clamped_offset().y, output.content_size.y)
    }

    #[allow(clippy::too_many_arguments)]
    fn mod_cell(
        &mut self,
        ui: &mut Ui,
        cell: Rect,
        installed: &InstalledMod,
        is_loader: bool,
        has_update: bool,
        is_selected: bool,
        _catalog: &Option<Arc<Catalog>>,
        acts: &mut Vec<Act>,
    ) {
        let t = self.theme;
        let id = &installed.id;
        let response = ui
            .interact(cell, Id::new(("mod-cell", &id.package.0)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let fill = if response.hovered() { t.hover } else { t.card };
        ui.painter().rect_filled(cell, CornerRadius::same(6), fill);
        if is_selected {
            ui.painter().rect_stroke(
                cell,
                CornerRadius::same(6),
                Stroke::new(1.5, t.accent),
                StrokeKind::Inside,
            );
        }
        let fade = if installed.enabled { 1.0 } else { 0.45 };
        let icon = Rect::from_min_size(
            pos2(cell.left() + 10.0, cell.center().y - 18.0),
            vec2(36.0, 36.0),
        );
        match self.images.get(&icon_url(id), 96) {
            Some(texture) => draw_texture(
                ui.painter(),
                &texture,
                icon,
                6,
                Color32::WHITE.gamma_multiply(fade),
            ),
            None => icon_placeholder(ui.painter(), icon, 6, &t),
        }
        let right_reserved = 70.0;
        let text_left = icon.right() + 12.0;
        let text_width_max = (cell.right() - right_reserved - text_left).max(40.0);
        let name = fit(
            ui.painter(),
            id.package.name(),
            &semibold(13.5),
            text_width_max,
        );
        ui.painter().text(
            pos2(text_left, cell.center().y - 9.0),
            Align2::LEFT_CENTER,
            name,
            semibold(13.5),
            t.text.gamma_multiply(fade),
        );
        let sub = format!("{} · {}", id.package.owner(), id.version);
        let sub_font = regular(11.5);
        let sub_text = fit(ui.painter(), &sub, &sub_font, text_width_max);
        let sub_rect = ui.painter().text(
            pos2(text_left, cell.center().y + 9.0),
            Align2::LEFT_CENTER,
            &sub_text,
            sub_font.clone(),
            t.dim.gamma_multiply(fade),
        );
        if has_update && sub_rect.right() + 60.0 < cell.right() - right_reserved + 40.0 {
            ui.painter().text(
                pos2(sub_rect.right() + 4.0, cell.center().y + 9.0),
                Align2::LEFT_CENTER,
                "· update",
                sub_font,
                t.accent_text,
            );
        }
        if is_loader {
            ui.painter().text(
                pos2(cell.right() - 14.0, cell.center().y),
                Align2::RIGHT_CENTER,
                "Required",
                regular(11.5),
                t.faint,
            );
        } else {
            let switch = Rect::from_center_size(
                pos2(cell.right() - 34.0, cell.center().y),
                vec2(36.0, 20.0),
            );
            let toggled = switch_at(
                ui,
                Id::new(("switch", &id.package.0)),
                switch,
                installed.enabled,
                &t,
            );
            if toggled.clicked() {
                acts.push(Act::Toggle(id.package.clone(), !installed.enabled));
                return;
            }
        }
        if response.clicked() {
            acts.push(Act::Pick(if is_selected {
                None
            } else {
                Some(id.package.clone())
            }));
        }
    }

    fn empty_mods(&mut self, ui: &mut Ui, rect: Rect, none_installed: bool, acts: &mut Vec<Act>) {
        let t = self.theme;
        let center = pos2(rect.center().x, rect.top() + 90.0);
        if none_installed {
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                "No mods in this profile yet",
                semibold(17.0),
                t.text,
            );
            ui.painter().text(
                pos2(center.x, center.y + 26.0),
                Align2::CENTER_CENTER,
                "Browse Thunderstore to add some, or import a profile code from a friend.",
                regular(13.0),
                t.dim,
            );
            let button = Rect::from_center_size(pos2(center.x, center.y + 70.0), vec2(140.0, 36.0));
            if button_at(
                ui,
                Id::new("empty-browse"),
                button,
                &t,
                "Browse mods",
                ButtonKind::Primary,
                true,
            )
            .clicked()
            {
                acts.push(Act::Tab(Tab::Browse));
            }
        } else {
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                "Nothing matches that search",
                regular(14.0),
                t.dim,
            );
        }
    }

    fn draw_detail(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        id: &PackageId,
        profile: &Profile,
        catalog: Option<Arc<Catalog>>,
        acts: &mut Vec<Act>,
    ) {
        let t = self.theme;
        let rounding = CornerRadius {
            se: self.corner,
            ..CornerRadius::ZERO
        };
        ui.painter().rect_filled(rect, rounding, t.panel);
        ui.painter().line_segment(
            [rect.left_top(), rect.left_bottom()],
            Stroke::new(1.0, t.line),
        );
        let installed = profile.has(id).cloned();
        let package = catalog
            .as_ref()
            .and_then(|catalog| catalog.get(id))
            .cloned();
        let chosen = self.view.as_ref().and_then(|view| view.chosen_version);

        let close = Rect::from_center_size(
            pos2(rect.right() - 22.0, rect.top() + 22.0),
            vec2(28.0, 28.0),
        );
        let close_response = ui
            .interact(close, Id::new("detail-close"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        draw_close_icon(
            ui.painter(),
            close.center(),
            5.0,
            if close_response.hovered() {
                t.text
            } else {
                t.dim
            },
        );
        if close_response.clicked() {
            acts.push(Act::Pick(None));
        }

        let inner = Rect::from_min_max(
            pos2(rect.left() + 20.0, rect.top() + 18.0),
            pos2(rect.right() - 20.0, rect.bottom() - 12.0),
        );
        let mut picked_version = chosen;
        let mut child = ui.new_child(UiBuilder::new().max_rect(inner));
        ScrollArea::vertical()
            .id_salt("detail-scroll")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.set_width(inner.width());
                let display_id = installed
                    .as_ref()
                    .map(|entry| entry.id.clone())
                    .or_else(|| package.as_ref().map(|package| package.latest_id()));
                let header = ui
                    .allocate_exact_size(vec2(inner.width(), 56.0), Sense::hover())
                    .0;
                let icon = Rect::from_min_size(header.min, vec2(56.0, 56.0));
                match display_id
                    .as_ref()
                    .and_then(|shown| self.images.get(&icon_url(shown), 128))
                {
                    Some(texture) => draw_texture(ui.painter(), &texture, icon, 8, Color32::WHITE),
                    None => icon_placeholder(ui.painter(), icon, 8, &t),
                }
                let name = fit(
                    ui.painter(),
                    id.name(),
                    &semibold(17.0),
                    header.width() - 56.0 - 12.0 - 30.0,
                );
                ui.painter().text(
                    pos2(icon.right() + 12.0, header.center().y - 10.0),
                    Align2::LEFT_CENTER,
                    name,
                    semibold(17.0),
                    t.text,
                );
                ui.painter().text(
                    pos2(icon.right() + 12.0, header.center().y + 11.0),
                    Align2::LEFT_CENTER,
                    format!("by {}", id.owner()),
                    regular(12.5),
                    t.dim,
                );
                ui.add_space(10.0);
                if let Some(package) = &package {
                    if !package.description.is_empty() {
                        ui.add(
                            Label::new(
                                RichText::new(&package.description)
                                    .font(regular(13.0))
                                    .color(t.text),
                            )
                            .wrap(),
                        );
                        ui.add_space(8.0);
                    }
                } else {
                    let note = if catalog.is_some() {
                        "This mod is no longer listed on Thunderstore."
                    } else {
                        "The mod list has not finished loading yet."
                    };
                    ui.add(Label::new(RichText::new(note).font(regular(13.0)).color(t.dim)).wrap());
                    ui.add_space(8.0);
                }
                let mut facts: Vec<(&str, String)> = Vec::new();
                if let Some(entry) = &installed {
                    facts.push(("Installed", entry.id.version.to_string()));
                }
                if let Some(package) = &package {
                    facts.push(("Latest", package.latest().version.to_string()));
                    facts.push(("Downloads", format_count(package.downloads())));
                    facts.push(("Size", format_size(package.latest().size)));
                    if !package.categories.is_empty() {
                        facts.push(("Tags", package.categories.join(", ")));
                    }
                }
                for (label, value) in facts {
                    let (row, _) =
                        ui.allocate_exact_size(vec2(inner.width(), 22.0), Sense::hover());
                    ui.painter().text(
                        row.left_center(),
                        Align2::LEFT_CENTER,
                        label,
                        regular(12.5),
                        t.faint,
                    );
                    let value = fit(ui.painter(), &value, &regular(12.5), row.width() - 96.0);
                    ui.painter().text(
                        pos2(row.left() + 96.0, row.center().y),
                        Align2::LEFT_CENTER,
                        value,
                        regular(12.5),
                        t.text,
                    );
                }
                ui.add_space(14.0);

                let latest_version = package.as_ref().map(|package| package.latest().version);
                let installed_version = installed.as_ref().map(|entry| entry.id.version);
                let button_row = |ui: &mut Ui| {
                    ui.allocate_exact_size(vec2(inner.width(), 38.0), Sense::hover())
                        .0
                };
                match (installed_version, latest_version, &package) {
                    (Some(have), Some(latest), _) if latest > have => {
                        let rect = button_row(ui);
                        let target = VersionId {
                            package: id.clone(),
                            version: latest,
                        };
                        if button_at(
                            ui,
                            Id::new("detail-update"),
                            rect,
                            &t,
                            &format!("Update to {latest}"),
                            ButtonKind::Primary,
                            true,
                        )
                        .clicked()
                        {
                            acts.push(Act::Install(target));
                        }
                        ui.add_space(6.0);
                    }
                    (None, Some(latest), Some(package)) => {
                        let version = picked_version.unwrap_or(latest);
                        let rect = button_row(ui);
                        let target = VersionId {
                            package: id.clone(),
                            version,
                        };
                        let busy = self.pending_install.contains(id);
                        let label = if busy {
                            "Installing…".to_string()
                        } else {
                            format!("Install {version}")
                        };
                        if button_at(
                            ui,
                            Id::new("detail-install"),
                            rect,
                            &t,
                            &label,
                            ButtonKind::Primary,
                            !busy,
                        )
                        .clicked()
                        {
                            acts.push(Act::Install(target));
                        }
                        ui.add_space(6.0);
                        if package.releases.len() > 1 {
                            ComboBox::from_id_salt("version-picker")
                                .selected_text(format!("Version {version}"))
                                .width(inner.width())
                                .show_ui(ui, |ui| {
                                    for release in &package.releases {
                                        let label = release.version.to_string();
                                        if ui
                                            .selectable_label(release.version == version, label)
                                            .clicked()
                                        {
                                            picked_version = Some(release.version);
                                        }
                                    }
                                });
                            ui.add_space(6.0);
                        }
                    }
                    _ => {}
                }
                if installed.is_some() {
                    let is_loader = self.loaders.contains_key(id);
                    if !is_loader {
                        let rect = button_row(ui);
                        if button_at(
                            ui,
                            Id::new("detail-remove"),
                            rect,
                            &t,
                            "Remove from profile",
                            ButtonKind::Danger,
                            true,
                        )
                        .clicked()
                        {
                            acts.push(Act::Remove(id.clone()));
                        }
                        ui.add_space(6.0);
                    }
                }
                if let Some(slug) = self.view.as_ref().map(|view| view.game.slug.clone()) {
                    let rect = button_row(ui);
                    if button_at(
                        ui,
                        Id::new("detail-web"),
                        rect,
                        &t,
                        "Open on Thunderstore",
                        ButtonKind::Subtle,
                        true,
                    )
                    .clicked()
                    {
                        let url = format!(
                            "https://thunderstore.io/c/{slug}/p/{}/{}/",
                            id.owner(),
                            id.name()
                        );
                        ui.ctx().open_url(OpenUrl::new_tab(url));
                    }
                }

                if let Some(package) = &package {
                    let dependencies = &package.latest().dependencies;
                    if !dependencies.is_empty() {
                        ui.add_space(14.0);
                        ui.label(RichText::new("Needs").font(semibold(12.5)).color(t.dim));
                        for dependency in dependencies {
                            let have = profile.has(&dependency.package).is_some();
                            let (row, _) =
                                ui.allocate_exact_size(vec2(inner.width(), 22.0), Sense::hover());
                            let label = fit(
                                ui.painter(),
                                dependency.package.name(),
                                &regular(12.5),
                                row.width() - 70.0,
                            );
                            ui.painter().text(
                                row.left_center(),
                                Align2::LEFT_CENTER,
                                label,
                                regular(12.5),
                                t.text,
                            );
                            ui.painter().text(
                                row.right_center(),
                                Align2::RIGHT_CENTER,
                                if have { "installed" } else { "will be added" },
                                regular(11.5),
                                if have { t.faint } else { t.accent2 },
                            );
                        }
                    }
                }
            });
        if picked_version != chosen {
            if let Some(view) = self.view.as_mut() {
                view.chosen_version = picked_version;
            }
        }
    }

    fn apply(&mut self, act: Act) {
        match act {
            Act::Back => self.leave_game(),
            Act::Settings => {
                self.previous_screen = self.screen;
                self.screen = Screen::Settings;
            }
            Act::Play(modded) => self.play(modded),
            Act::Select(index) => self.select_profile(index),
            Act::NewProfile => self.dialog = Some(Dialog::NewProfile(String::new())),
            Act::Rename(index) => {
                if self.refuse_while_working(index) {
                    return;
                }
                self.select_profile(index);
                let name = self
                    .view
                    .as_ref()
                    .map(|view| view.profile().name.clone())
                    .unwrap_or_default();
                self.dialog = Some(Dialog::RenameProfile(name));
            }
            Act::Delete(index) => {
                if self.refuse_while_working(index) {
                    return;
                }
                self.select_profile(index);
                self.dialog = Some(Dialog::DeleteProfile);
            }
            Act::Import => {
                let Some(view) = self.view.as_ref() else {
                    return;
                };
                let r2 = find_r2modman(&self.env.config_home, &self.env.home, &view.game.folder);
                self.dialog = Some(Dialog::Import(ImportDialog {
                    code: String::new(),
                    r2,
                    loading: false,
                }));
            }
            Act::Share => {
                let Some(view) = self.view.as_ref() else {
                    return;
                };
                let job = Job::Share {
                    profile: view.profile().dir.clone(),
                    slug: view.game.slug.clone(),
                };
                self.dialog = Some(Dialog::Share(ShareState::Working));
                self.submit(job);
            }
            Act::Tab(tab) => {
                if let Some(view) = self.view.as_mut() {
                    view.tab = tab;
                    view.selected = None;
                    view.browse.dirty = true;
                }
                if tab == Tab::Config {
                    self.refresh_derived();
                    if let Some(view) = self.view.as_mut() {
                        if view.config.open.is_none() {
                            if let Some(first) = view.config.files.first().cloned() {
                                view.config.open(first);
                            }
                        }
                    }
                }
            }
            Act::Pick(id) => {
                if let Some(view) = self.view.as_mut() {
                    view.selected = id;
                    view.chosen_version = None;
                }
            }
            Act::Toggle(package, enabled) => {
                let Some(view) = self.view.as_ref() else {
                    return;
                };
                let job = Job::SetEnabled {
                    profile: view.profile().dir.clone(),
                    game: view.game.clone(),
                    id: package,
                    enabled,
                };
                self.submit(job);
            }
            Act::Install(id) => {
                let Some(view) = self.view.as_ref() else {
                    return;
                };
                self.pending_install.insert(id.package.clone());
                let job = Job::Install {
                    profile: view.profile().dir.clone(),
                    game: view.game.clone(),
                    wanted: vec![id],
                };
                self.submit(job);
            }
            Act::Remove(package) => self.request_remove(package),
            Act::UpdateAll => {
                let Some(view) = self.view.as_ref() else {
                    return;
                };
                let wanted: Vec<VersionId> = view
                    .updates
                    .iter()
                    .map(|update| update.latest.clone())
                    .collect();
                for id in &wanted {
                    self.pending_install.insert(id.package.clone());
                }
                let job = Job::Install {
                    profile: view.profile().dir.clone(),
                    game: view.game.clone(),
                    wanted,
                };
                self.submit(job);
            }
            Act::RetrySync => {
                let Some(view) = self.view.as_ref() else {
                    return;
                };
                let game = view.game.clone();
                self.syncing.insert(game.slug.clone());
                self.sync_errors.remove(&game.slug);
                self.submit(Job::Sync { game });
            }
        }
    }

    fn play(&mut self, modded: bool) {
        let Some(view) = self.view.as_ref() else {
            return;
        };
        if !self.installed_games.contains(&view.game.steam_id) {
            let message = if view.game.steam_id == 0 {
                format!(
                    "{} can only be launched through Steam, and it isn't a Steam game.",
                    view.game.name
                )
            } else {
                format!("{} is not installed in Steam.", view.game.name)
            };
            self.toast(message, true);
            return;
        }
        let job = Job::Launch {
            profile: view.profile().dir.clone(),
            game: view.game.clone(),
            modded,
        };
        self.submit(job);
    }

    pub fn request_remove(&mut self, package: PackageId) {
        let Some(view) = self.view.as_ref() else {
            return;
        };
        let ids = view.profile().ids();
        let names: Vec<String> = match self.catalog() {
            Some(catalog) => dependents(&catalog, &ids, &package)
                .iter()
                .map(|id| id.package.name().to_string())
                .collect(),
            None => Vec::new(),
        };
        if names.is_empty() {
            self.confirm_remove(package);
        } else {
            self.dialog = Some(Dialog::Remove {
                id: package,
                dependents: names,
            });
        }
    }

    pub fn confirm_remove(&mut self, package: PackageId) {
        let Some(view) = self.view.as_mut() else {
            return;
        };
        if view.selected.as_ref() == Some(&package) {
            view.selected = None;
        }
        let job = Job::Remove {
            profile: view.profile().dir.clone(),
            game: view.game.clone(),
            id: package,
        };
        self.submit(job);
    }
}
