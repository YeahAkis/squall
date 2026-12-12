use std::mem;
use std::path::PathBuf;

use eframe::egui::{
    pos2, vec2, Align2, Color32, Context, CornerRadius, CursorIcon, Frame, Id, Key, Label, Margin,
    Modal, Rect, RichText, Sense, Stroke, StrokeKind, TextEdit, Ui,
};

use crate::interchange::{Manifest, Pack};
use crate::jobs::Job;
use crate::profile;

use super::app::{App, Dialog, Preview, ShareState};
use super::kit::{button_at, fit, spinner, ButtonKind};
use super::theme::{regular, semibold, Theme};

fn dialog_frame(t: &Theme) -> Frame {
    Frame::new()
        .fill(t.panel)
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(24))
}

fn heading(ui: &mut Ui, t: &Theme, text: &str) {
    ui.label(RichText::new(text).font(semibold(17.0)).color(t.text));
    ui.add_space(8.0);
}

fn body(ui: &mut Ui, t: &Theme, text: &str) {
    ui.add(Label::new(RichText::new(text).font(regular(13.0)).color(t.dim)).wrap());
}

fn buttons(
    ui: &mut Ui,
    t: &Theme,
    id: &str,
    primary: Option<(&str, bool, ButtonKind)>,
    secondary: &str,
) -> (bool, bool) {
    ui.add_space(16.0);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let mut confirmed = false;
    let mut cancelled = false;
    let mut right = row.right();
    if let Some((label, enabled, kind)) = primary {
        let rect = Rect::from_min_size(pos2(right - 130.0, row.top()), vec2(130.0, 34.0));
        confirmed = button_at(ui, Id::new((id, "ok")), rect, t, label, kind, enabled).clicked();
        right = rect.left() - 8.0;
    }
    let rect = Rect::from_min_size(pos2(right - 90.0, row.top()), vec2(90.0, 34.0));
    cancelled = button_at(
        ui,
        Id::new((id, "cancel")),
        rect,
        t,
        secondary,
        ButtonKind::Subtle,
        true,
    )
    .clicked()
        || cancelled;
    (confirmed, cancelled)
}

fn name_field(ui: &mut Ui, text: &mut String, hint: &str, fresh: bool) -> bool {
    let response = ui.add(
        TextEdit::singleline(text)
            .hint_text(hint)
            .font(regular(14.0))
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(10, 8)),
    );
    if fresh {
        response.request_focus();
    }
    response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
}

impl App {
    pub fn dialogs(&mut self, ctx: &Context) {
        let Some(dialog) = self.dialog.take() else {
            self.dialog_seen = None;
            return;
        };
        let fresh = self.dialog_seen != Some(mem::discriminant(&dialog));
        self.dialog_seen = Some(mem::discriminant(&dialog));
        let t = self.theme;
        let mut keep = true;
        let mut next: Option<Dialog> = None;
        let mut dialog = dialog;
        let modal = Modal::new(Id::new("dialog"))
            .backdrop_color(Color32::TRANSPARENT)
            .frame(dialog_frame(&t));
        let response = modal.show(ctx, |ui| {
            ui.set_width(400.0);
            match &mut dialog {
                Dialog::NewProfile(name) => {
                    heading(ui, &t, "New profile");
                    body(ui, &t, "Each profile has its own mods and settings, so you can switch between setups.");
                    ui.add_space(12.0);
                    let submitted = name_field(ui, name, "Profile name", fresh);
                    let (ok, cancel) = buttons(ui, &t, "new", Some(("Create", !name.trim().is_empty(), ButtonKind::Primary)), "Cancel");
                    if ok || (submitted && !name.trim().is_empty()) {
                        self.create_profile(name.trim());
                        keep = false;
                    }
                    if cancel {
                        keep = false;
                    }
                }
                Dialog::RenameProfile(name) => {
                    heading(ui, &t, "Rename profile");
                    let submitted = name_field(ui, name, "Profile name", fresh);
                    let (ok, cancel) = buttons(ui, &t, "rename", Some(("Rename", !name.trim().is_empty(), ButtonKind::Primary)), "Cancel");
                    if ok || (submitted && !name.trim().is_empty()) {
                        self.rename_profile(name.trim());
                        keep = false;
                    }
                    if cancel {
                        keep = false;
                    }
                }
                Dialog::DeleteProfile => {
                    let (name, only) = self
                        .view
                        .as_ref()
                        .map(|view| (view.profile().name.clone(), view.profiles.len() <= 1))
                        .unwrap_or_default();
                    heading(ui, &t, &format!("Delete “{name}”?"));
                    if only {
                        body(ui, &t, "This is your only profile, so it can't be deleted. Create another one first.");
                    } else {
                        body(ui, &t, "Its mods and settings will be removed from this computer. Downloaded mods stay cached, so nothing has to be fetched again if you rebuild it.");
                    }
                    let (ok, cancel) = buttons(ui, &t, "delete", Some(("Delete", !only, ButtonKind::Danger)), "Cancel");
                    if ok {
                        self.delete_profile();
                        keep = false;
                    }
                    if cancel {
                        keep = false;
                    }
                }
                Dialog::Remove { id, dependents } => {
                    heading(ui, &t, &format!("Remove {}?", id.name()));
                    let list = dependents.join(", ");
                    body(ui, &t, &format!("{list} needs this mod and may stop working without it."));
                    let (ok, cancel) = buttons(ui, &t, "remove", Some(("Remove anyway", true, ButtonKind::Danger)), "Cancel");
                    if ok {
                        self.confirm_remove(id.clone());
                        keep = false;
                    }
                    if cancel {
                        keep = false;
                    }
                }
                Dialog::Import(state) => {
                    heading(ui, &t, "Import a profile");
                    body(ui, &t, "Paste a profile code from Thunderstore or r2modman, or pick a profile file.");
                    ui.add_space(12.0);
                    let submitted = name_field(ui, &mut state.code, "Profile code", fresh);
                    ui.add_space(8.0);
                    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                    let code_button = Rect::from_min_size(row.min, vec2(130.0, 34.0));
                    let ready = !state.code.trim().is_empty() && !state.loading;
                    if button_at(ui, Id::new("import-code"), code_button, &t, "Import code", ButtonKind::Primary, ready).clicked() || (submitted && ready) {
                        state.loading = true;
                        let code = state.code.clone();
                        self.submit(Job::ReadCode(code));
                    }
                    let file_button = Rect::from_min_size(pos2(code_button.right() + 8.0, row.top()), vec2(130.0, 34.0));
                    if button_at(ui, Id::new("import-file"), file_button, &t, "Choose file…", ButtonKind::Ghost, !state.loading).clicked() {
                        self.pick_file(None);
                    }
                    if state.loading {
                        spinner(ui, pos2(row.right() - 14.0, row.center().y), 8.0, t.accent);
                    }
                    if !state.r2.is_empty() {
                        ui.add_space(16.0);
                        ui.label(RichText::new("From r2modman on this computer").font(semibold(12.5)).color(t.dim));
                        ui.add_space(4.0);
                        let found = state.r2.clone();
                        for (index, other) in found.iter().enumerate() {
                            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                            ui.painter().rect_filled(row, CornerRadius::same(6), t.card);
                            let label = fit(ui.painter(), &other.name, &regular(13.0), row.width() - 110.0);
                            ui.painter().text(pos2(row.left() + 12.0, row.center().y), Align2::LEFT_CENTER, label, regular(13.0), t.text);
                            let button = Rect::from_center_size(pos2(row.right() - 46.0, row.center().y), vec2(80.0, 26.0));
                            if button_at(ui, Id::new(("import-r2", index)), button, &t, "Import", ButtonKind::Subtle, !state.loading).clicked() {
                                state.loading = true;
                                self.submit(Job::ReadR2(other.clone()));
                            }
                            ui.add_space(4.0);
                        }
                    }
                    let (_, cancel) = buttons(ui, &t, "import", None, "Close");
                    if cancel {
                        keep = false;
                    }
                }
                Dialog::Preview(preview) => {
                    let (confirm, cancel) = self.preview_dialog(ui, preview, fresh);
                    if confirm {
                        keep = false;
                    }
                    if cancel {
                        keep = false;
                    }
                }
                Dialog::Share(state) => {
                    heading(ui, &t, "Share this profile");
                    match state {
                        ShareState::Working => {
                            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                            spinner(ui, pos2(row.left() + 12.0, row.center().y), 8.0, t.accent);
                            ui.painter().text(pos2(row.left() + 34.0, row.center().y), Align2::LEFT_CENTER, "Uploading…", regular(13.0), t.dim);
                        }
                        ShareState::Code(code) => {
                            body(ui, &t, "Send this code to a friend. They can paste it in Import and get the same mods and settings.");
                            ui.add_space(10.0);
                            let mut shown = code.clone();
                            ui.add(
                                TextEdit::singleline(&mut shown)
                                    .font(regular(14.0))
                                    .desired_width(f32::INFINITY)
                                    .margin(Margin::symmetric(10, 8)),
                            );
                            ui.add_space(8.0);
                            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                            let copy = Rect::from_min_size(row.min, vec2(120.0, 34.0));
                            if button_at(ui, Id::new("share-copy"), copy, &t, "Copy code", ButtonKind::Primary, true).clicked() {
                                ui.ctx().copy_text(code.clone());
                            }
                            let save = Rect::from_min_size(pos2(copy.right() + 8.0, row.top()), vec2(130.0, 34.0));
                            if button_at(ui, Id::new("share-file"), save, &t, "Save as file…", ButtonKind::Ghost, true).clicked() {
                                let name = self.view.as_ref().map(|view| format!("{}.r2z", view.profile().name)).unwrap_or_default();
                                self.pick_file(Some(name));
                            }
                        }
                        ShareState::TooLarge => {
                            body(ui, &t, "This profile is too big to share as a code. Save it as a file instead and send that.");
                            ui.add_space(10.0);
                            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                            let save = Rect::from_min_size(row.min, vec2(150.0, 34.0));
                            if button_at(ui, Id::new("share-file"), save, &t, "Save as file…", ButtonKind::Primary, true).clicked() {
                                let name = self.view.as_ref().map(|view| format!("{}.r2z", view.profile().name)).unwrap_or_default();
                                self.pick_file(Some(name));
                            }
                        }
                    }
                    let (_, cancel) = buttons(ui, &t, "share", None, "Close");
                    if cancel {
                        keep = false;
                    }
                }
            }
        });
        if response.should_close() {
            keep = false;
        }
        if keep {
            self.dialog = Some(dialog);
        }
        if let Some(open) = next.take() {
            self.dialog = Some(open);
        }
    }

    fn preview_dialog(&mut self, ui: &mut Ui, preview: &mut Preview, fresh: bool) -> (bool, bool) {
        let t = self.theme;
        let catalog = self.catalog();
        let slug = self
            .view
            .as_ref()
            .map(|view| view.game.slug.clone())
            .unwrap_or_default();
        let manifest = &preview.pack.manifest;
        let gone: Vec<String> = match &catalog {
            Some(catalog) => manifest
                .mods
                .iter()
                .filter(|entry| {
                    catalog.release(&entry.id).is_none() && catalog.get(&entry.id.package).is_none()
                })
                .map(|entry| entry.id.package.name().to_string())
                .collect(),
            None => Vec::new(),
        };
        heading(ui, &t, "Import profile");
        let total = manifest.mods.len();
        body(
            ui,
            &t,
            &format!("{total} mods will be downloaded and set up in a new profile."),
        );
        if let Some(community) = &manifest.community {
            if *community != slug {
                ui.add_space(6.0);
                ui.add(
                    Label::new(
                        RichText::new(format!(
                            "This profile was made for a different game ({community})."
                        ))
                        .font(regular(12.5))
                        .color(t.accent2),
                    )
                    .wrap(),
                );
            }
        }
        if !gone.is_empty() {
            ui.add_space(6.0);
            let shown = gone.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
            let extra = gone.len().saturating_sub(5);
            let tail = if extra > 0 {
                format!(" and {extra} more")
            } else {
                String::new()
            };
            ui.add(
                Label::new(
                    RichText::new(format!(
                        "Not on Thunderstore anymore, so they'll be skipped: {shown}{tail}"
                    ))
                    .font(regular(12.5))
                    .color(t.accent2),
                )
                .wrap(),
            );
        }
        ui.add_space(12.0);
        ui.label(
            RichText::new("Profile name")
                .font(semibold(12.5))
                .color(t.dim),
        );
        ui.add_space(4.0);
        let submitted = name_field(ui, &mut preview.name, "Profile name", fresh);
        let enabled = !preview.name.trim().is_empty();
        let (ok, cancel) = buttons(
            ui,
            &t,
            "preview",
            Some(("Import", enabled, ButtonKind::Primary)),
            "Cancel",
        );
        if (ok || (submitted && enabled)) && enabled {
            let game = self.view.as_ref().map(|view| view.game.clone());
            if let Some(game) = game {
                let pack = mem::replace(
                    &mut preview.pack,
                    Pack {
                        manifest: Manifest {
                            name: String::new(),
                            community: None,
                            mods: Vec::new(),
                        },
                        files: tempfile::TempDir::new().expect("a temporary folder"),
                    },
                );
                if let Some(profile) = self.create_profile(preview.name.trim()) {
                    self.submit(Job::Import {
                        profile,
                        game,
                        pack,
                    });
                }
                return (true, false);
            }
        }
        (false, cancel)
    }

    fn create_profile(&mut self, name: &str) -> Option<PathBuf> {
        let view = self.view.as_ref()?;
        let slug = view.game.slug.clone();
        match profile::create(&self.paths, &slug, name) {
            Ok(created) => {
                let dir = created.dir.clone();
                let view = self.view.as_mut()?;
                view.sizes.insert(dir.clone(), 0);
                view.profiles.push(created);
                let index = view.profiles.len() - 1;
                self.select_profile(index);
                Some(dir)
            }
            Err(error) => {
                self.toast(format!("Could not create the profile: {error:#}"), true);
                None
            }
        }
    }

    fn rename_profile(&mut self, name: &str) {
        let Some(view) = self.view.as_mut() else {
            return;
        };
        let current = view.current;
        let slug = view.game.slug.clone();
        let old_dir = view.profiles[current].dir.clone();
        match profile::rename(&mut view.profiles[current], name) {
            Ok(()) => {
                let size = view.sizes.remove(&old_dir).unwrap_or(0);
                let renamed = view.profiles[current].clone();
                view.sizes.insert(renamed.dir.clone(), size);
                self.settings.last_profile.insert(slug, renamed.name);
                let _ = self.settings.save(&self.paths);
                self.refresh_derived();
            }
            Err(error) => self.toast(format!("{error:#}"), true),
        }
    }

    fn delete_profile(&mut self) {
        let Some(view) = self.view.as_mut() else {
            return;
        };
        if view.profiles.len() <= 1 {
            return;
        }
        let removed = view.profiles.remove(view.current);
        view.sizes.remove(&removed.dir);
        let result = profile::delete(removed);
        if let Err(error) = result {
            self.toast(format!("Could not delete the profile: {error:#}"), true);
        }
        self.select_profile(0);
    }

    pub fn status_overlay(&mut self, ui: &mut Ui, full: Rect) {
        let t = self.theme;
        let slug = self.view.as_ref().map(|view| view.game.slug.clone());
        let syncing = slug
            .as_ref()
            .is_some_and(|slug| self.syncing.contains(slug));
        let failed = slug
            .as_ref()
            .and_then(|slug| self.sync_errors.get(slug))
            .filter(|_| !syncing && self.catalog().is_some())
            .cloned();
        let mut y = full.bottom() - 16.0;

        let busy_text = self
            .progress
            .as_ref()
            .map(|(label, done, total)| {
                (
                    format!("{label} · {} of {total}", (done + 1).min(*total)),
                    *done as f32 / (*total).max(1) as f32,
                )
            })
            .or_else(|| syncing.then(|| ("Updating the mod list…".to_string(), -1.0)));
        if let Some((text, fraction)) = busy_text {
            let card = Rect::from_min_size(pos2(full.left() + 24.0, y - 40.0), vec2(330.0, 40.0));
            ui.painter()
                .rect_filled(card, CornerRadius::same(8), t.panel);
            ui.painter().rect_stroke(
                card,
                CornerRadius::same(8),
                Stroke::new(1.0, t.line),
                StrokeKind::Inside,
            );
            spinner(ui, pos2(card.left() + 20.0, card.center().y), 7.0, t.accent);
            let label = fit(ui.painter(), &text, &regular(12.5), card.width() - 56.0);
            ui.painter().text(
                pos2(card.left() + 38.0, card.center().y - 2.0),
                Align2::LEFT_CENTER,
                label,
                regular(12.5),
                t.text,
            );
            if fraction >= 0.0 {
                let track = Rect::from_min_size(
                    pos2(card.left() + 12.0, card.bottom() - 5.0),
                    vec2(card.width() - 24.0, 2.0),
                );
                ui.painter()
                    .rect_filled(track, CornerRadius::same(1), t.line);
                let filled = Rect::from_min_size(
                    track.min,
                    vec2(track.width() * fraction.clamp(0.04, 1.0), 2.0),
                );
                ui.painter()
                    .rect_filled(filled, CornerRadius::same(1), t.accent);
            }
            y -= 48.0;
        }
        if let Some(error) = failed {
            let card = Rect::from_min_size(pos2(full.left() + 24.0, y - 40.0), vec2(330.0, 40.0));
            ui.painter()
                .rect_filled(card, CornerRadius::same(8), t.panel);
            ui.painter().rect_stroke(
                card,
                CornerRadius::same(8),
                Stroke::new(1.0, t.danger),
                StrokeKind::Inside,
            );
            let label = fit(
                ui.painter(),
                "Could not refresh the mod list",
                &regular(12.5),
                210.0,
            );
            ui.painter().text(
                pos2(card.left() + 14.0, card.center().y),
                Align2::LEFT_CENTER,
                label,
                regular(12.5),
                t.text,
            );
            let retry = Rect::from_center_size(
                pos2(card.right() - 44.0, card.center().y),
                vec2(70.0, 26.0),
            );
            let response = button_at(
                ui,
                Id::new("status-retry"),
                retry,
                &t,
                "Retry",
                ButtonKind::Ghost,
                true,
            )
            .on_hover_text(error);
            if response.clicked() {
                if let Some(view) = self.view.as_ref() {
                    let game = view.game.clone();
                    self.syncing.insert(game.slug.clone());
                    self.sync_errors.remove(&game.slug);
                    self.submit(Job::Sync { game });
                }
            }
        }

        let mut dismissed = None;
        let mut toast_y = full.bottom() - 16.0;
        for (index, toast) in self.toasts.iter().enumerate().rev() {
            let width = 380.0_f32.min(full.width() - 48.0);
            let galley =
                ui.painter()
                    .layout(toast.text.clone(), regular(12.5), t.text, width - 40.0);
            let height = galley.size().y + 24.0;
            let card = Rect::from_min_size(
                pos2(full.right() - 24.0 - width, toast_y - height),
                vec2(width, height),
            );
            let response = ui
                .interact(card, Id::new(("toast", index)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            ui.painter()
                .rect_filled(card, CornerRadius::same(8), t.panel);
            let edge = if toast.error { t.danger } else { t.accent };
            ui.painter().rect_stroke(
                card,
                CornerRadius::same(8),
                Stroke::new(1.0, edge),
                StrokeKind::Inside,
            );
            ui.painter()
                .galley(pos2(card.left() + 16.0, card.top() + 12.0), galley, t.text);
            if response.clicked() {
                dismissed = Some(index);
            }
            toast_y = card.top() - 8.0;
        }
        if let Some(index) = dismissed {
            self.toasts.remove(index);
        }
    }
}
