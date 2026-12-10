use std::sync::Arc;

use eframe::egui::{
    pos2, vec2, Align2, Color32, ComboBox, CornerRadius, CursorIcon, Id, Rect, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, UiBuilder,
};

use crate::catalog::{icon_url, Catalog, Sort};
use crate::fsutil::{format_count, format_size};
use crate::ident::PackageId;
use crate::layout::columns;
use crate::profile::Profile;

use super::app::{sort_label, App};
use super::game_view::{Act, PAD};
use super::kit::{
    button_at, draw_texture, fit, icon_placeholder, pill_at, spinner, text_width, ButtonKind,
};
use super::theme::{regular, semibold};

const ROW_HEIGHT: f32 = 76.0;
const ROW_GAP: f32 = 6.0;
const FILTER_BAR: f32 = 44.0;

impl App {
    pub fn draw_browse(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        profile: &Profile,
        catalog: Option<Arc<Catalog>>,
        selected: Option<&PackageId>,
        acts: &mut Vec<Act>,
    ) -> (f32, f32) {
        let t = self.theme;
        let Some(catalog) = catalog else {
            self.browse_waiting(ui, rect, acts);
            return (0.0, 0.0);
        };
        self.run_browse_query();
        let Some(view) = self.view.as_ref() else {
            return (0.0, 0.0);
        };
        let results = view.browse.results.clone();
        let sort = view.browse.query.sort;
        let category = view.browse.query.category.clone();

        let bar = Rect::from_min_size(rect.min, vec2(rect.width(), FILTER_BAR));
        let mut x = bar.left() + PAD;
        let mut new_sort = None;
        for (index, candidate) in [Sort::Downloads, Sort::Newest, Sort::Updated, Sort::Rating]
            .into_iter()
            .enumerate()
        {
            let (pill, response) = pill_at(
                ui,
                Id::new(("sort", index)),
                pos2(x, bar.center().y),
                sort_label(candidate),
                sort == candidate,
                &t,
            );
            x = pill.right() + 6.0;
            if response.clicked() {
                new_sort = Some(candidate);
            }
        }
        let count_label = format!("{} mods", format_count(results.len() as u64));
        ui.painter().text(
            pos2(bar.right() - PAD, bar.center().y),
            Align2::RIGHT_CENTER,
            &count_label,
            regular(12.0),
            t.faint,
        );
        let count_width = text_width(ui.painter(), &count_label, &regular(12.0));
        let combo_rect = Rect::from_min_size(
            pos2(
                bar.right() - PAD - count_width - 14.0 - 170.0,
                bar.center().y - 14.0,
            ),
            vec2(170.0, 28.0),
        );
        let mut new_category = category.clone();
        let categories = self
            .view
            .as_ref()
            .map(|view| view.categories.clone())
            .unwrap_or_default();
        ui.scope_builder(UiBuilder::new().max_rect(combo_rect), |ui| {
            ComboBox::from_id_salt("category")
                .width(170.0)
                .selected_text(
                    category
                        .clone()
                        .unwrap_or_else(|| "All categories".to_string()),
                )
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(category.is_none(), "All categories")
                        .clicked()
                    {
                        new_category = None;
                    }
                    for name in &categories {
                        if ui
                            .selectable_label(category.as_ref() == Some(name), name)
                            .clicked()
                        {
                            new_category = Some(name.clone());
                        }
                    }
                });
        });
        if new_sort.is_some() || new_category != category {
            if let Some(view) = self.view.as_mut() {
                if let Some(sort) = new_sort {
                    view.browse.query.sort = sort;
                }
                view.browse.query.category = new_category;
                view.browse.dirty = true;
            }
        }

        let list = Rect::from_min_max(pos2(rect.left(), bar.bottom()), rect.max);
        if results.is_empty() {
            ui.painter().text(
                pos2(list.center().x, list.top() + 70.0),
                Align2::CENTER_CENTER,
                "No mods match that search",
                regular(14.0),
                t.dim,
            );
            return (0.0, 0.0);
        }
        let per_row = columns(list.width());
        let rows = results.len().div_ceil(per_row);
        let mut child = ui.new_child(UiBuilder::new().max_rect(list));
        child.spacing_mut().item_spacing.y = ROW_GAP;
        let output = ScrollArea::vertical()
            .id_salt("browse-scroll")
            .auto_shrink([false, false])
            .show_rows(&mut child, ROW_HEIGHT, rows, |ui, range| {
                for row in range {
                    let (strip, _) =
                        ui.allocate_exact_size(vec2(list.width(), ROW_HEIGHT), Sense::hover());
                    let gap = 10.0;
                    let width =
                        (strip.width() - PAD * 2.0 - gap * (per_row as f32 - 1.0)) / per_row as f32;
                    for column in 0..per_row {
                        let Some(&index) = results.get(row * per_row + column) else {
                            break;
                        };
                        let cell = Rect::from_min_size(
                            pos2(
                                strip.left() + PAD + column as f32 * (width + gap),
                                strip.top(),
                            ),
                            vec2(width, ROW_HEIGHT),
                        );
                        self.browse_cell(ui, cell, &catalog, index, profile, selected, acts);
                    }
                }
            });
        (output.state.clamped_offset().y, output.content_size.y)
    }

    #[allow(clippy::too_many_arguments)]
    fn browse_cell(
        &mut self,
        ui: &mut Ui,
        cell: Rect,
        catalog: &Catalog,
        index: usize,
        profile: &Profile,
        selected: Option<&PackageId>,
        acts: &mut Vec<Act>,
    ) {
        let t = self.theme;
        let package = catalog.at(index);
        let latest = package.latest_id();
        let response = ui
            .interact(
                cell,
                Id::new(("browse-cell", &package.id.0)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let fill = if response.hovered() { t.hover } else { t.card };
        ui.painter().rect_filled(cell, CornerRadius::same(6), fill);
        if selected == Some(&package.id) {
            ui.painter().rect_stroke(
                cell,
                CornerRadius::same(6),
                Stroke::new(1.5, t.accent),
                StrokeKind::Inside,
            );
        }
        let icon = Rect::from_min_size(
            pos2(cell.left() + 12.0, cell.center().y - 24.0),
            vec2(48.0, 48.0),
        );
        match self.images.get(&icon_url(&latest), 128) {
            Some(texture) => draw_texture(ui.painter(), &texture, icon, 8, Color32::WHITE),
            None => icon_placeholder(ui.painter(), icon, 8, &t),
        }
        let text_left = icon.right() + 12.0;
        let action_width = 86.0;
        let max_text = (cell.right() - action_width - 12.0 - text_left).max(60.0);
        let name = fit(ui.painter(), &package.name, &semibold(13.5), max_text);
        ui.painter().text(
            pos2(text_left, cell.top() + 17.0),
            Align2::LEFT_CENTER,
            name,
            semibold(13.5),
            t.text,
        );
        let meta = format!(
            "{} · {} downloads · {}",
            package.owner,
            format_count(package.downloads()),
            format_size(package.latest().size)
        );
        let meta = fit(ui.painter(), &meta, &regular(11.5), max_text);
        ui.painter().text(
            pos2(text_left, cell.top() + 36.0),
            Align2::LEFT_CENTER,
            meta,
            regular(11.5),
            t.dim,
        );
        let description = fit(ui.painter(), &package.description, &regular(12.0), max_text);
        ui.painter().text(
            pos2(text_left, cell.top() + 56.0),
            Align2::LEFT_CENTER,
            description,
            regular(12.0),
            t.faint,
        );

        let action = Rect::from_center_size(
            pos2(cell.right() - 12.0 - 37.0, cell.center().y),
            vec2(74.0, 28.0),
        );
        let have = profile.has(&package.id).map(|entry| entry.id.version);
        let pending = self.pending_install.contains(&package.id);
        match have {
            Some(version) if version < package.latest().version => {
                if button_at(
                    ui,
                    Id::new(("browse-update", &package.id.0)),
                    action,
                    &t,
                    "Update",
                    ButtonKind::Primary,
                    !pending,
                )
                .clicked()
                {
                    acts.push(Act::Install(latest.clone()));
                    return;
                }
            }
            Some(_) => {
                ui.painter().text(
                    action.center(),
                    Align2::CENTER_CENTER,
                    "Installed",
                    regular(12.0),
                    t.faint,
                );
            }
            None => {
                let label = if pending { "Adding…" } else { "Add" };
                if button_at(
                    ui,
                    Id::new(("browse-add", &package.id.0)),
                    action,
                    &t,
                    label,
                    ButtonKind::Ghost,
                    !pending,
                )
                .clicked()
                {
                    acts.push(Act::Install(latest.clone()));
                    return;
                }
            }
        }
        if response.clicked() {
            let already = selected == Some(&package.id);
            acts.push(Act::Pick(if already {
                None
            } else {
                Some(package.id.clone())
            }));
        }
    }

    fn browse_waiting(&mut self, ui: &mut Ui, rect: Rect, acts: &mut Vec<Act>) {
        let t = self.theme;
        let slug = self
            .view
            .as_ref()
            .map(|view| view.game.slug.clone())
            .unwrap_or_default();
        let center = pos2(rect.center().x, rect.top() + 110.0);
        if let Some(error) = self
            .sync_errors
            .get(&slug)
            .filter(|_| !self.syncing.contains(&slug))
        {
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                "Could not download the mod list",
                semibold(16.0),
                t.text,
            );
            let detail = fit(ui.painter(), error, &regular(12.0), rect.width() - 80.0);
            ui.painter().text(
                pos2(center.x, center.y + 24.0),
                Align2::CENTER_CENTER,
                detail,
                regular(12.0),
                t.dim,
            );
            let button = Rect::from_center_size(pos2(center.x, center.y + 62.0), vec2(110.0, 34.0));
            if button_at(
                ui,
                Id::new("retry-sync"),
                button,
                &t,
                "Try again",
                ButtonKind::Primary,
                true,
            )
            .clicked()
            {
                acts.push(Act::RetrySync);
            }
            return;
        }
        spinner(ui, pos2(center.x, center.y - 10.0), 10.0, t.accent);
        ui.painter().text(
            pos2(center.x, center.y + 22.0),
            Align2::CENTER_CENTER,
            "Downloading the mod list… the first time takes a minute",
            regular(13.0),
            t.dim,
        );
    }
}
