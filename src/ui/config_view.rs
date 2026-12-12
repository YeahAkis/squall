use eframe::egui::{
    pos2, vec2, Align2, ComboBox, CornerRadius, CursorIcon, DragValue, Id, PopupCloseBehavior,
    Rect, ScrollArea, Sense, Stroke, TextEdit, Ui, UiBuilder,
};

use crate::cfg::{flag_set, toggle_flag, Kind};

use super::app::App;
use super::game_view::{Act, PAD};
use super::kit::{fit, switch_at};
use super::theme::{regular, semibold};

const LIST_WIDTH: f32 = 230.0;

impl App {
    pub fn draw_config(&mut self, ui: &mut Ui, rect: Rect, _acts: &mut Vec<Act>) {
        let t = self.theme;
        let Some(view) = self.view.as_ref() else {
            return;
        };
        let files = view.config.files.clone();
        let open = view.config.open.clone();
        let root = view.profile().dir.join("BepInEx").join("config");
        if files.is_empty() {
            let center = pos2(rect.center().x, rect.top() + 90.0);
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                "No config files yet",
                semibold(17.0),
                t.text,
            );
            ui.painter().text(
                pos2(center.x, center.y + 26.0),
                Align2::CENTER_CENTER,
                "Mods create their settings the first time you start the game.",
                regular(13.0),
                t.dim,
            );
            return;
        }

        let list = Rect::from_min_size(rect.min, vec2(LIST_WIDTH, rect.height()));
        let rounding = CornerRadius {
            sw: self.corner,
            ..CornerRadius::ZERO
        };
        ui.painter().rect_filled(list, rounding, t.panel);
        ui.painter().line_segment(
            [list.right_top(), list.right_bottom()],
            Stroke::new(1.0, t.line),
        );
        let mut child = ui.new_child(UiBuilder::new().max_rect(list));
        let mut clicked = None;
        ScrollArea::vertical()
            .id_salt("config-files")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space(8.0);
                for (index, path) in files.iter().enumerate() {
                    let (row, _) =
                        ui.allocate_exact_size(vec2(LIST_WIDTH - 16.0, 30.0), Sense::hover());
                    let row = row.translate(vec2(8.0, 0.0));
                    let response = ui
                        .interact(row, Id::new(("config-file", index)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    let selected = open.as_ref() == Some(path);
                    if selected {
                        ui.painter()
                            .rect_filled(row, CornerRadius::same(6), t.accent_soft);
                    } else if response.hovered() {
                        ui.painter()
                            .rect_filled(row, CornerRadius::same(6), t.hover);
                    }
                    let name = path
                        .strip_prefix(&root)
                        .unwrap_or(path)
                        .with_extension("")
                        .to_string_lossy()
                        .into_owned();
                    let name = fit(ui.painter(), &name, &regular(12.5), row.width() - 20.0);
                    let color = if selected { t.text } else { t.dim };
                    ui.painter().text(
                        pos2(row.left() + 10.0, row.center().y),
                        Align2::LEFT_CENTER,
                        name,
                        regular(12.5),
                        color,
                    );
                    if response.clicked() {
                        clicked = Some(path.clone());
                    }
                }
            });
        if let (Some(path), Some(view)) = (clicked, self.view.as_mut()) {
            view.config.open(path);
        }

        let body = Rect::from_min_max(pos2(list.right(), rect.top()), rect.max);
        let Some(view) = self.view.as_mut() else {
            return;
        };
        let filter = view.config.filter.to_lowercase();
        let Some(mut file) = view.config.file.take() else {
            ui.painter().text(
                pos2(body.center().x, body.top() + 80.0),
                Align2::CENTER_CENTER,
                "Pick a file on the left",
                regular(14.0),
                t.dim,
            );
            return;
        };
        let mut changed = false;
        let mut child = ui.new_child(UiBuilder::new().max_rect(body));
        ScrollArea::vertical()
            .id_salt(("config-body", &open))
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.add_space(10.0);
                let width = body.width() - PAD * 2.0;
                let mut last_section = String::from("\u{0}");
                for index in 0..file.entries.len() {
                    let entry = file.entries[index].clone();
                    let haystack = format!("{} {} {}", entry.section, entry.key, entry.description)
                        .to_lowercase();
                    if !filter.is_empty() && !haystack.contains(&filter) {
                        continue;
                    }
                    if entry.section != last_section {
                        last_section = entry.section.clone();
                        let (row, _) =
                            ui.allocate_exact_size(vec2(body.width(), 34.0), Sense::hover());
                        ui.painter().text(
                            pos2(row.left() + PAD, row.bottom() - 8.0),
                            Align2::LEFT_CENTER,
                            entry.section.to_uppercase(),
                            semibold(11.5),
                            t.accent_text,
                        );
                    }
                    let control_width = 210.0;
                    let text_width = (width - control_width - 20.0).max(120.0);
                    let galley = ui.painter().layout(
                        entry.description.clone(),
                        regular(12.0),
                        t.dim,
                        text_width,
                    );
                    let height = (28.0 + galley.size().y + 14.0).max(52.0);
                    let (row, _) =
                        ui.allocate_exact_size(vec2(body.width(), height), Sense::hover());
                    ui.painter().line_segment(
                        [
                            pos2(row.left() + PAD, row.bottom()),
                            pos2(row.right() - PAD, row.bottom()),
                        ],
                        Stroke::new(1.0, t.line),
                    );
                    ui.painter().text(
                        pos2(row.left() + PAD, row.top() + 18.0),
                        Align2::LEFT_CENTER,
                        &entry.key,
                        semibold(13.0),
                        t.text,
                    );
                    ui.painter()
                        .galley(pos2(row.left() + PAD, row.top() + 32.0), galley, t.dim);

                    let control = Rect::from_min_size(
                        pos2(row.right() - PAD - control_width, row.top() + 10.0),
                        vec2(control_width, 28.0),
                    );
                    let mut new_value: Option<String> = None;
                    let mut controls = ui.new_child(UiBuilder::new().max_rect(row));
                    match &entry.kind {
                        Kind::Bool => {
                            let on = entry.value.eq_ignore_ascii_case("true");
                            let switch = Rect::from_min_size(
                                pos2(control.right() - 36.0, control.top() + 4.0),
                                vec2(36.0, 20.0),
                            );
                            if switch_at(ui, Id::new(("cfg-switch", index)), switch, on, &t)
                                .clicked()
                            {
                                new_value = Some(if on { "false" } else { "true" }.to_string());
                            }
                        }
                        Kind::Number { float, min, max } => {
                            let mut value: f64 = entry.value.parse().unwrap_or(0.0);
                            let before = value;
                            controls.scope_builder(UiBuilder::new().max_rect(control), |ui| {
                                let mut drag =
                                    DragValue::new(&mut value).clamp_existing_to_range(false);
                                if let (Some(low), Some(high)) = (min, max) {
                                    drag = drag.range(*low..=*high);
                                }
                                drag = if *float {
                                    drag.speed(0.01).max_decimals(4)
                                } else {
                                    drag.speed(0.2).max_decimals(0)
                                };
                                ui.add_sized(vec2(control_width, 28.0), drag);
                            });
                            if value != before {
                                new_value = Some(if *float {
                                    format!("{value}")
                                } else {
                                    format!("{}", value.round() as i64)
                                });
                            }
                        }
                        Kind::Choice(options) => {
                            controls.scope_builder(UiBuilder::new().max_rect(control), |ui| {
                                ComboBox::from_id_salt(("cfg-choice", index))
                                    .width(control_width)
                                    .selected_text(entry.value.clone())
                                    .show_ui(ui, |ui| {
                                        for option in options {
                                            if ui
                                                .selectable_label(&entry.value == option, option)
                                                .clicked()
                                            {
                                                new_value = Some(option.clone());
                                            }
                                        }
                                    });
                            });
                        }
                        Kind::Flags(options) => {
                            controls.scope_builder(UiBuilder::new().max_rect(control), |ui| {
                                ComboBox::from_id_salt(("cfg-flags", index))
                                    .width(control_width)
                                    .selected_text(entry.value.clone())
                                    .truncate()
                                    .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                                    .show_ui(ui, |ui| {
                                        for option in options {
                                            let on = flag_set(&entry.value, option);
                                            if ui.selectable_label(on, option).clicked() {
                                                new_value = Some(toggle_flag(
                                                    &entry.value,
                                                    option,
                                                    options,
                                                ));
                                            }
                                        }
                                    });
                            });
                        }
                        Kind::Text => {
                            let mut text = entry.value.clone();
                            controls.scope_builder(UiBuilder::new().max_rect(control), |ui| {
                                let edit =
                                    TextEdit::singleline(&mut text).desired_width(control_width);
                                if ui.add_sized(vec2(control_width, 28.0), edit).changed() {
                                    new_value = Some(text.clone());
                                }
                            });
                        }
                    }
                    if let Some(default) = &entry.default {
                        if default != &entry.value && new_value.is_none() {
                            let reset = Rect::from_min_size(
                                pos2(control.right() - 60.0, control.bottom() + 4.0),
                                vec2(60.0, 18.0),
                            );
                            let response = ui
                                .interact(reset, Id::new(("cfg-reset", index)), Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(format!("Default: {default}"));
                            let color = if response.hovered() { t.text } else { t.faint };
                            ui.painter().text(
                                reset.right_center(),
                                Align2::RIGHT_CENTER,
                                "Reset",
                                regular(11.5),
                                color,
                            );
                            if response.clicked() {
                                new_value = Some(default.clone());
                            }
                        }
                    }
                    if let Some(value) = new_value {
                        file.set(index, &value);
                        changed = true;
                    }
                }
                ui.add_space(20.0);
            });
        if let Some(view) = self.view.as_mut() {
            view.config.file = Some(file);
        }
        if changed {
            self.save_config();
        }
    }
}
