pub const HERO_FULL: f32 = 220.0;
pub const HERO_COMPACT: f32 = 56.0;
pub const WIDE_LAYOUT: f32 = 900.0;

pub fn hero_height(scroll: f32) -> f32 {
    (HERO_FULL - scroll.max(0.0)).max(HERO_COMPACT)
}

pub fn columns(width: f32) -> usize {
    if width >= WIDE_LAYOUT {
        2
    } else {
        1
    }
}

pub fn can_collapse_hero(content_height: f32, viewport_when_compact: f32) -> bool {
    content_height > viewport_when_compact + (HERO_FULL - HERO_COMPACT) + 8.0
}
