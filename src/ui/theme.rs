use std::sync::Arc;

use eframe::egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke,
    TextStyle, ThemePreference,
};

use crate::palette::{mix, Palette};

const REGULAR: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");
const EXTRABOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-ExtraBold.ttf");

const BASE_BG: [u8; 3] = [13, 13, 14];
const BASE_PANEL: [u8; 3] = [20, 20, 21];
const BASE_CARD: [u8; 3] = [25, 25, 27];
const BASE_HOVER: [u8; 3] = [33, 33, 36];
const BASE_LINE: [u8; 3] = [40, 40, 44];

const NEUTRAL_TINT: [f32; 5] = [0.028, 0.034, 0.04, 0.05, 0.05];
const BANNER_TINT: [f32; 5] = [0.08, 0.1, 0.12, 0.15, 0.2];

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,
    pub accent_text: Color32,
    pub accent2: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
}

fn rgb(color: [u8; 3]) -> Color32 {
    Color32::from_rgb(color[0], color[1], color[2])
}

impl Theme {
    pub fn neutral() -> Theme {
        let palette = Palette {
            tint: [100, 100, 108],
            ..Palette::default()
        };
        Theme::build(palette, NEUTRAL_TINT)
    }

    pub fn for_game(palette: Palette, match_banner: bool) -> Theme {
        if match_banner {
            Theme::build(palette, BANNER_TINT)
        } else {
            Theme::neutral()
        }
    }

    fn build(palette: Palette, [bg, panel, card, hover, line]: [f32; 5]) -> Theme {
        let tinted = |base: [u8; 3], amount: f32| rgb(mix(base, palette.tint, amount));
        let accent = rgb(palette.accent);
        Theme {
            bg: tinted(BASE_BG, bg),
            panel: tinted(BASE_PANEL, panel),
            card: tinted(BASE_CARD, card),
            hover: tinted(BASE_HOVER, hover),
            line: tinted(BASE_LINE, line),
            text: Color32::from_rgb(236, 236, 238),
            dim: Color32::from_rgb(150, 150, 158),
            faint: Color32::from_rgb(98, 98, 106),
            accent,
            accent_hover: rgb(mix(palette.accent, [255, 255, 255], 0.14)),
            accent_text: rgb(mix(palette.accent, [255, 255, 255], 0.3)),
            accent_soft: Color32::from_rgba_unmultiplied(
                palette.accent[0],
                palette.accent[1],
                palette.accent[2],
                38,
            ),
            accent2: rgb(palette.accent2),
            on_accent: Color32::WHITE,
            danger: Color32::from_rgb(224, 84, 84),
        }
    }
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn extrabold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("extrabold".into()))
}

pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        ("inter", REGULAR),
        ("inter-semibold", SEMIBOLD),
        ("inter-extrabold", EXTRABOLD),
    ] {
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
    }
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let with_fallback = |first: &str| {
        let mut list = vec![first.to_string()];
        list.extend(fallback.iter().cloned());
        list
    };
    fonts
        .families
        .insert(FontFamily::Proportional, with_fallback("inter"));
    fonts.families.insert(
        FontFamily::Name("semibold".into()),
        with_fallback("inter-semibold"),
    );
    fonts.families.insert(
        FontFamily::Name("extrabold".into()),
        with_fallback("inter-extrabold"),
    );
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &Context, theme: &Theme) {
    ctx.set_theme(ThemePreference::Dark);
    let theme = *theme;
    ctx.all_styles_mut(move |style| {
        style.text_styles.insert(TextStyle::Body, regular(13.5));
        style.text_styles.insert(TextStyle::Button, semibold(13.0));
        style.text_styles.insert(TextStyle::Small, regular(11.5));
        style.text_styles.insert(TextStyle::Heading, semibold(20.0));
        style
            .text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.5));
        style.spacing.item_spacing = [8.0, 6.0].into();
        style.spacing.button_padding = [12.0, 6.0].into();
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        style.spacing.scroll.bar_outer_margin = 4.0;

        let visuals = &mut style.visuals;
        visuals.panel_fill = theme.bg;
        visuals.window_fill = theme.panel;
        visuals.window_stroke = Stroke::new(1.0, theme.line);
        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.menu_corner_radius = CornerRadius::same(8);
        visuals.extreme_bg_color = theme.bg;
        visuals.faint_bg_color = theme.card;
        visuals.override_text_color = None;
        visuals.hyperlink_color = theme.accent;
        visuals.selection.bg_fill = theme.accent_soft;
        visuals.selection.stroke = Stroke::new(1.0, theme.accent);

        let radius = CornerRadius::same(6);
        let states = [
            (&mut visuals.widgets.noninteractive, theme.panel, theme.dim),
            (&mut visuals.widgets.inactive, theme.card, theme.text),
            (&mut visuals.widgets.hovered, theme.hover, theme.text),
            (&mut visuals.widgets.active, theme.hover, theme.text),
            (&mut visuals.widgets.open, theme.hover, theme.text),
        ];
        for (widget, fill, text) in states {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke = Stroke::new(1.0, theme.line);
            widget.fg_stroke = Stroke::new(1.0, text);
            widget.corner_radius = radius;
            widget.expansion = 0.0;
        }
    });
}

pub fn monospace(size: f32) -> FontId {
    FontId::monospace(size)
}
