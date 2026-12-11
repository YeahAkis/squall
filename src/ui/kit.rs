use std::sync::Arc;

use eframe::egui::epaint::RectShape;
use eframe::egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Galley, Id, Painter,
    Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextEdit, TextureHandle, Ui, UiBuilder,
};

use super::theme::{regular, semibold, Theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Ghost,
    Subtle,
    Danger,
}

pub fn text_width(painter: &Painter, text: &str, font: &FontId) -> f32 {
    painter
        .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x
}

pub fn fit(painter: &Painter, text: &str, font: &FontId, max: f32) -> String {
    if text_width(painter, text, font) <= max {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut low, mut high) = (0usize, chars.len());
    while low < high {
        let middle = (low + high).div_ceil(2);
        let candidate: String = chars[..middle].iter().collect::<String>() + "…";
        if text_width(painter, &candidate, font) <= max {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    chars[..low]
        .iter()
        .collect::<String>()
        .trim_end()
        .to_string()
        + "…"
}

pub fn wrapped(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> Arc<Galley> {
    painter.layout(text.to_string(), font, color, width)
}

pub fn chip_at(ui: &Ui, id: Id, rect: Rect, theme: &Theme, label: &str, active: bool) -> Response {
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let fill = match (active, response.hovered()) {
        (true, false) => theme.accent,
        (true, true) => theme.accent_hover,
        (false, false) => Color32::from_black_alpha(170),
        (false, true) => Color32::from_black_alpha(230),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        semibold(11.5),
        Color32::WHITE,
    );
    response
}

pub fn button_at(
    ui: &Ui,
    id: Id,
    rect: Rect,
    theme: &Theme,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    let hovered = enabled && response.hovered();
    let (fill, text, stroke) = match kind {
        ButtonKind::Primary => (
            if hovered {
                theme.accent_hover
            } else {
                theme.accent
            },
            theme.on_accent,
            Stroke::NONE,
        ),
        ButtonKind::Ghost => (
            if hovered { theme.hover } else { theme.card },
            theme.text,
            Stroke::new(1.0, theme.line),
        ),
        ButtonKind::Subtle => (
            if hovered {
                theme.hover
            } else {
                Color32::TRANSPARENT
            },
            if hovered { theme.text } else { theme.dim },
            Stroke::NONE,
        ),
        ButtonKind::Danger => (
            if hovered {
                theme.hover
            } else {
                Color32::TRANSPARENT
            },
            theme.danger,
            Stroke::new(1.0, theme.line),
        ),
    };
    let fade = if enabled { 1.0 } else { 0.45 };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(6), fill.gamma_multiply(fade));
    if stroke != Stroke::NONE {
        painter.rect_stroke(rect, CornerRadius::same(6), stroke, StrokeKind::Inside);
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        semibold(13.0),
        text.gamma_multiply(fade),
    );
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

pub fn switch_at(ui: &Ui, id: Id, rect: Rect, on: bool, theme: &Theme) -> Response {
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let progress = ui.ctx().animate_bool_with_time(id, on, 0.12);
    let track = if on {
        theme.accent
    } else {
        theme.line.gamma_multiply(1.0)
    };
    let track = if response.hovered() && !on {
        theme.faint
    } else {
        track
    };
    let radius = rect.height() / 2.0;
    ui.painter()
        .rect_filled(rect, CornerRadius::same(radius as u8), track);
    let inset = 2.5;
    let knob_radius = radius - inset;
    let left = rect.left() + radius;
    let right = rect.right() - radius;
    let center = pos2(left + (right - left) * progress, rect.center().y);
    let knob = if on { Color32::WHITE } else { theme.dim };
    ui.painter().circle_filled(center, knob_radius, knob);
    response
}

#[allow(clippy::too_many_arguments)]
pub fn tab_at(
    ui: &Ui,
    id: Id,
    left_center: Pos2,
    label: &str,
    active: bool,
    theme: &Theme,
    font: FontId,
    height: f32,
) -> (Rect, Response) {
    let width = text_width(ui.painter(), label, &font) + 28.0;
    let rect = Rect::from_min_size(
        pos2(left_center.x, left_center.y - height / 2.0),
        vec2(width, height),
    );
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let color = if active {
        theme.text
    } else if response.hovered() {
        theme.text.gamma_multiply(0.85)
    } else {
        theme.dim
    };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, color);
    if active {
        let underline = Rect::from_min_size(
            pos2(rect.left() + 8.0, rect.bottom() - 2.0),
            vec2(width - 16.0, 2.0),
        );
        ui.painter()
            .rect_filled(underline, CornerRadius::same(1), theme.accent);
    }
    (rect, response)
}

pub fn link_at(
    ui: &Ui,
    id: Id,
    anchor: Align2,
    pos: Pos2,
    label: &str,
    font: FontId,
    theme: &Theme,
) -> Response {
    let width = text_width(ui.painter(), label, &font);
    let size = vec2(width + 8.0, 24.0);
    let rect = anchor.anchor_size(pos, size);
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let color = if response.hovered() {
        theme.text
    } else {
        theme.dim
    };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, color);
    response
}

pub fn pill_at(
    ui: &Ui,
    id: Id,
    left_center: Pos2,
    label: &str,
    active: bool,
    theme: &Theme,
) -> (Rect, Response) {
    let font = semibold(12.0);
    let width = text_width(ui.painter(), label, &font) + 22.0;
    let rect = Rect::from_min_size(pos2(left_center.x, left_center.y - 13.0), vec2(width, 26.0));
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let (fill, text) = if active {
        (theme.accent_soft, theme.accent)
    } else if response.hovered() {
        (theme.hover, theme.text)
    } else {
        (theme.card, theme.dim)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(13), fill);
    if active {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(13),
            Stroke::new(1.0, theme.accent),
            StrokeKind::Inside,
        );
    }
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, text);
    (rect, response)
}

pub fn search_field(ui: &mut Ui, theme: &Theme, rect: Rect, text: &mut String, hint: &str) -> bool {
    let painter = ui.painter().clone();
    painter.rect_filled(rect, CornerRadius::same(6), theme.card);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, theme.line),
        StrokeKind::Inside,
    );
    draw_search_icon(
        &painter,
        pos2(rect.left() + 15.0, rect.center().y),
        theme.faint,
    );
    let inner = Rect::from_min_max(
        pos2(rect.left() + 30.0, rect.top() + 2.0),
        pos2(rect.right() - 28.0, rect.bottom() - 2.0),
    );
    let mut changed = false;
    ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
        let edit = TextEdit::singleline(text)
            .hint_text(hint)
            .frame(Frame::NONE)
            .font(regular(13.5))
            .desired_width(inner.width())
            .align(Align2::LEFT_CENTER);
        let response = ui.add_sized(inner.size(), edit);
        changed = response.changed();
    });
    if !text.is_empty() {
        let close =
            Rect::from_center_size(pos2(rect.right() - 14.0, rect.center().y), vec2(20.0, 20.0));
        let response = ui
            .interact(
                close,
                ui.scope_id().with(("clear", rect.min.x as i32)),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let color = if response.hovered() {
            theme.text
        } else {
            theme.faint
        };
        draw_close_icon(&painter, close.center(), 4.0, color);
        if response.clicked() {
            text.clear();
            changed = true;
        }
    }
    changed
}

pub fn draw_search_icon(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    painter.circle_stroke(center + vec2(-1.0, -1.0), 4.5, stroke);
    painter.line_segment([center + vec2(2.4, 2.4), center + vec2(6.0, 6.0)], stroke);
}

pub fn draw_close_icon(painter: &Painter, center: Pos2, half: f32, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    painter.line_segment(
        [center + vec2(-half, -half), center + vec2(half, half)],
        stroke,
    );
    painter.line_segment(
        [center + vec2(-half, half), center + vec2(half, -half)],
        stroke,
    );
}

pub fn draw_chevron_left(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    painter.line_segment([center + vec2(2.5, -5.0), center + vec2(-2.5, 0.0)], stroke);
    painter.line_segment([center + vec2(-2.5, 0.0), center + vec2(2.5, 5.0)], stroke);
}

pub fn draw_plus(painter: &Painter, center: Pos2, half: f32, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    painter.line_segment(
        [center + vec2(-half, 0.0), center + vec2(half, 0.0)],
        stroke,
    );
    painter.line_segment(
        [center + vec2(0.0, -half), center + vec2(0.0, half)],
        stroke,
    );
}

pub fn draw_texture(
    painter: &Painter,
    texture: &TextureHandle,
    rect: Rect,
    radius: u8,
    tint: Color32,
) {
    let size = texture.resolution_vec2();
    let target = rect.width() / rect.height();
    let source = size.x / size.y;
    let uv = if source > target {
        let visible = target / source;
        Rect::from_min_max(
            pos2((1.0 - visible) / 2.0, 0.0),
            pos2((1.0 + visible) / 2.0, 1.0),
        )
    } else {
        let visible = source / target;
        Rect::from_min_max(
            pos2(0.0, (1.0 - visible) / 2.0),
            pos2(1.0, (1.0 + visible) / 2.0),
        )
    };
    let shape =
        RectShape::filled(rect, CornerRadius::same(radius), tint).with_texture(texture.id(), uv);
    painter.add(Shape::Rect(shape));
}

pub fn icon_placeholder(painter: &Painter, rect: Rect, radius: u8, theme: &Theme) {
    painter.rect_filled(rect, CornerRadius::same(radius), theme.hover);
}

pub fn spinner(ui: &Ui, center: Pos2, radius: f32, color: Color32) {
    let time = ui.input(|input| input.time) as f32;
    let start = time * 5.0;
    let steps = 14;
    let points: Vec<Pos2> = (0..=steps)
        .map(|index| {
            let angle = start + (index as f32 / steps as f32) * 4.2;
            center + vec2(angle.cos(), angle.sin()) * radius
        })
        .collect();
    ui.painter()
        .add(Shape::line(points, Stroke::new(2.0, color)));
    ui.ctx().request_repaint();
}
