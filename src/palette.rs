pub const FALLBACK_ACCENT: [u8; 3] = [240, 80, 45];

const BINS: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub accent: [u8; 3],
    pub accent2: [u8; 3],
    pub tint: [u8; 3],
}

impl Default for Palette {
    fn default() -> Palette {
        Palette::from_accent(FALLBACK_ACCENT)
    }
}

impl Palette {
    pub fn from_accent(accent: [u8; 3]) -> Palette {
        let (hue, _, _) = rgb_to_hsv(accent);
        Palette {
            accent,
            accent2: hsv_to_rgb((hue + 28.0) % 360.0, 0.55, 1.0),
            tint: hsv_to_rgb(hue, 0.8, 0.8),
        }
    }
}

pub fn rgb_to_hsv(color: [u8; 3]) -> (f32, f32, f32) {
    let r = color[0] as f32 / 255.0;
    let g = color[1] as f32 / 255.0;
    let b = color[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let saturation = if max == 0.0 { 0.0 } else { delta / max };
    (hue.rem_euclid(360.0), saturation, max)
}

pub fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> [u8; 3] {
    let chroma = value * saturation;
    let sector = hue.rem_euclid(360.0) / 60.0;
    let x = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let offset = value - chroma;
    let channel = |part: f32| ((part + offset) * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(r), channel(g), channel(b)]
}

pub fn mix(from: [u8; 3], to: [u8; 3], amount: f32) -> [u8; 3] {
    let channel = |index: usize| {
        let blended = from[index] as f32 * (1.0 - amount) + to[index] as f32 * amount;
        blended.round().clamp(0.0, 255.0) as u8
    };
    [channel(0), channel(1), channel(2)]
}

fn hue_distance(a: f32, b: f32) -> f32 {
    let difference = (a - b).abs() % 360.0;
    difference.min(360.0 - difference)
}

#[derive(Clone, Copy, Default)]
struct Bin {
    weight: f32,
    red: f32,
    green: f32,
    blue: f32,
}

impl Bin {
    fn average(&self) -> [u8; 3] {
        let channel = |sum: f32| (sum / self.weight).round().clamp(0.0, 255.0) as u8;
        [channel(self.red), channel(self.green), channel(self.blue)]
    }
}

pub fn from_rgba(pixels: &[u8], width: usize, height: usize) -> Palette {
    let total = width * height;
    if total == 0 || pixels.len() < total * 4 {
        return Palette::default();
    }
    let step = ((total as f32 / 40_000.0).sqrt().ceil() as usize).max(1);
    let mut bins = [Bin::default(); BINS];
    for y in (0..height).step_by(step) {
        for x in (0..width).step_by(step) {
            let at = (y * width + x) * 4;
            if pixels[at + 3] < 128 {
                continue;
            }
            let color = [pixels[at], pixels[at + 1], pixels[at + 2]];
            let (hue, saturation, value) = rgb_to_hsv(color);
            if saturation < 0.25 || value < 0.2 {
                continue;
            }
            let weight = saturation.powf(1.5) * value;
            let bin = &mut bins[((hue / 360.0) * BINS as f32) as usize % BINS];
            bin.weight += weight;
            bin.red += color[0] as f32 * weight;
            bin.green += color[1] as f32 * weight;
            bin.blue += color[2] as f32 * weight;
        }
    }
    let Some((best_index, best)) = bins
        .iter()
        .enumerate()
        .filter(|(_, bin)| bin.weight > 0.0)
        .max_by(|a, b| a.1.weight.total_cmp(&b.1.weight))
    else {
        return Palette::default();
    };
    let (hue, saturation, value) = rgb_to_hsv(best.average());
    let accent = hsv_to_rgb(hue, saturation.clamp(0.6, 0.86), value.clamp(0.86, 0.96));
    let accent_hue = hue;
    let second = bins
        .iter()
        .enumerate()
        .filter(|(index, bin)| {
            *index != best_index
                && bin.weight >= best.weight * 0.12
                && hue_distance(rgb_to_hsv(bin.average()).0, accent_hue) >= 40.0
        })
        .max_by(|a, b| a.1.weight.total_cmp(&b.1.weight));
    let derived = Palette::from_accent(accent);
    let accent2 = match second {
        Some((_, bin)) => {
            let (hue, saturation, value) = rgb_to_hsv(bin.average());
            hsv_to_rgb(hue, saturation.clamp(0.5, 0.9), value.clamp(0.85, 1.0))
        }
        None => derived.accent2,
    };
    Palette {
        accent,
        accent2,
        tint: derived.tint,
    }
}
