use eframe::egui::{
    pos2, vec2, Align2, Area, Color32, Context, CornerRadius, CursorIcon, Id, LayerId, Order,
    PointerButton, Pos2, Rect, ResizeDirection, Sense, Stroke, StrokeKind, Ui, ViewportCommand,
};

use super::app::{App, Screen};
use super::kit::draw_close_icon;
use super::theme::semibold;

pub const TITLE_HEIGHT: f32 = 34.0;
const RADIUS: u8 = 10;
const EDGE: f32 = 4.0;
const CORNER_GRAB: f32 = 14.0;
const BUTTON_WIDTH: f32 = 44.0;

#[derive(Clone, Copy)]
enum Control {
    Close,
    Maximize,
    Minimize,
}

pub fn corner_radius(maximized: bool) -> u8 {
    if maximized {
        0
    } else {
        RADIUS
    }
}

pub fn resize_direction(window: Rect, pointer: Pos2, maximized: bool) -> Option<ResizeDirection> {
    if maximized || !window.contains(pointer) {
        return None;
    }
    let left = pointer.x - window.left();
    let right = window.right() - pointer.x;
    let top = pointer.y - window.top();
    let bottom = window.bottom() - pointer.y;
    if left.min(right).min(top).min(bottom) > EDGE {
        return None;
    }
    let west = left <= CORNER_GRAB;
    let east = right <= CORNER_GRAB;
    let north = top <= CORNER_GRAB;
    let south = bottom <= CORNER_GRAB;
    Some(match (north, south, west, east) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (true, _, _, true) => ResizeDirection::NorthEast,
        (_, true, true, _) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        (true, ..) => ResizeDirection::North,
        (_, true, ..) => ResizeDirection::South,
        (_, _, true, _) => ResizeDirection::West,
        _ => ResizeDirection::East,
    })
}

fn resize_cursor(direction: ResizeDirection) -> CursorIcon {
    match direction {
        ResizeDirection::North => CursorIcon::ResizeNorth,
        ResizeDirection::South => CursorIcon::ResizeSouth,
        ResizeDirection::East => CursorIcon::ResizeEast,
        ResizeDirection::West => CursorIcon::ResizeWest,
        ResizeDirection::NorthEast => CursorIcon::ResizeNorthEast,
        ResizeDirection::NorthWest => CursorIcon::ResizeNorthWest,
        ResizeDirection::SouthEast => CursorIcon::ResizeSouthEast,
        ResizeDirection::SouthWest => CursorIcon::ResizeSouthWest,
    }
}

pub fn is_maximized(ctx: &Context) -> bool {
    ctx.input(|input| {
        let viewport = input.viewport();
        viewport.maximized.unwrap_or(false) || viewport.fullscreen.unwrap_or(false)
    })
}

impl App {
    pub(super) fn window_frame(&mut self, ctx: &Context, window: Rect) {
        let maximized = is_maximized(ctx);
        let bar = Rect::from_min_size(window.min, vec2(window.width(), TITLE_HEIGHT));
        let area = Area::new(Id::new("title-bar"))
            .order(Order::Foreground)
            .fixed_pos(bar.min)
            .constrain(false)
            .show(ctx, |ui| self.title_bar(ui, bar, maximized));
        ctx.move_to_top(area.response.layer_id);
        if maximized {
            return;
        }
        ctx.layer_painter(LayerId::new(Order::Tooltip, Id::new("window-border")))
            .rect_stroke(
                window,
                CornerRadius::same(self.corner),
                Stroke::new(1.0, self.theme.line),
                StrokeKind::Inside,
            );
        resize_handles(ctx, window);
    }

    fn title_bar(&self, ui: &mut Ui, bar: Rect, maximized: bool) {
        let t = self.theme;
        let ctx = ui.ctx().clone();
        ui.set_clip_rect(bar);
        let drag = ui.allocate_rect(bar, Sense::click_and_drag());
        if drag.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
        } else if drag.drag_started_by(PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        ui.painter().rect_filled(
            bar,
            CornerRadius {
                nw: self.corner,
                ne: self.corner,
                sw: 0,
                se: 0,
            },
            t.panel,
        );
        if self.screen != Screen::Games {
            ui.painter().text(
                pos2(bar.left() + 14.0, bar.center().y),
                Align2::LEFT_CENTER,
                "squall",
                semibold(12.5),
                t.dim,
            );
        }
        let mut right = bar.right();
        for control in [Control::Close, Control::Maximize, Control::Minimize] {
            let rect = Rect::from_min_max(
                pos2(right - BUTTON_WIDTH, bar.top()),
                pos2(right, bar.bottom()),
            );
            right = rect.left();
            let close = matches!(control, Control::Close);
            let response = ui.interact(
                rect,
                Id::new(("window-control", control as u8)),
                Sense::click(),
            );
            let hovered = response.hovered();
            if hovered {
                let rounding = CornerRadius {
                    ne: if close { self.corner } else { 0 },
                    ..CornerRadius::ZERO
                };
                let fill = if close { t.danger } else { t.hover };
                ui.painter().rect_filled(rect, rounding, fill);
            }
            let color = match (hovered, close) {
                (true, true) => Color32::WHITE,
                (true, false) => t.text,
                (false, _) => t.dim,
            };
            draw_control(ui, control, rect.center(), maximized, color);
            if response.clicked() {
                ctx.send_viewport_cmd(match control {
                    Control::Close => ViewportCommand::Close,
                    Control::Maximize => ViewportCommand::Maximized(!maximized),
                    Control::Minimize => ViewportCommand::Minimized(true),
                });
            }
        }
    }
}

fn draw_control(ui: &Ui, control: Control, center: Pos2, maximized: bool, color: Color32) {
    let painter = ui.painter();
    let stroke = Stroke::new(1.3, color);
    let square = |offset: f32, size: f32| {
        painter.rect_stroke(
            Rect::from_center_size(center + vec2(offset, -offset), vec2(size, size)),
            CornerRadius::same(1),
            stroke,
            StrokeKind::Middle,
        );
    };
    match control {
        Control::Close => draw_close_icon(painter, center, 4.5, color),
        Control::Maximize if maximized => {
            square(-1.5, 7.0);
            painter.line_segment(
                [center + vec2(-1.0, -5.0), center + vec2(5.0, -5.0)],
                stroke,
            );
            painter.line_segment([center + vec2(5.0, -5.0), center + vec2(5.0, 1.0)], stroke);
        }
        Control::Maximize => square(0.0, 9.0),
        Control::Minimize => {
            painter.line_segment([center + vec2(-5.0, 0.0), center + vec2(5.0, 0.0)], stroke);
        }
    }
}

fn resize_handles(ctx: &Context, window: Rect) {
    let edges = [
        Rect::from_min_size(window.min, vec2(window.width(), EDGE)),
        Rect::from_min_max(pos2(window.left(), window.bottom() - EDGE), window.max),
        Rect::from_min_size(window.min, vec2(EDGE, window.height())),
        Rect::from_min_max(pos2(window.right() - EDGE, window.top()), window.max),
    ];
    for (index, edge) in edges.into_iter().enumerate() {
        let area = Area::new(Id::new(("resize-edge", index)))
            .order(Order::Foreground)
            .fixed_pos(edge.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(edge);
                ui.allocate_rect(edge, Sense::drag())
            });
        ctx.move_to_top(area.response.layer_id);
        let handle = area.inner;
        let Some(direction) = handle
            .interact_pointer_pos()
            .or_else(|| handle.hover_pos())
            .and_then(|pointer| resize_direction(window, pointer, false))
        else {
            continue;
        };
        ctx.set_cursor_icon(resize_cursor(direction));
        if handle.drag_started_by(PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}
