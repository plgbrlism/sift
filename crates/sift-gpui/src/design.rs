//! Material 3 tonal roles generated from a user seed color.

use std::cell::Cell;

pub const DEFAULT_SEED: u32 = 0x4A7C59;
pub const RADIUS: f32 = 12.0;
pub const SPACING: f32 = 8.0;
pub const TITLEBAR_HEIGHT: f32 = 56.0;
pub const TAB_HEIGHT: f32 = 44.0;
pub const GRID_PADDING: f32 = 24.0;
pub const GRID_GAP: f32 = 16.0;
pub const ROW_HEIGHT: f32 = 192.0;
pub const TILE_HEIGHT: f32 = 176.0;
pub const MIN_TILE_WIDTH: f32 = 168.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub primary: u32,
    pub on_primary: u32,
    pub primary_container: u32,
    pub on_primary_container: u32,
    pub primary_hover: u32,
    pub primary_active: u32,
    pub secondary_container: u32,
    pub tertiary: u32,
    pub error: u32,
    pub on_error: u32,
    pub error_container: u32,
    pub on_error_container: u32,
    pub success: u32,
    pub warning: u32,
    pub background: u32,
    pub surface: u32,
    pub surface_container_lowest: u32,
    pub surface_container_low: u32,
    pub surface_container: u32,
    pub surface_container_high: u32,
    pub surface_container_highest: u32,
    pub on_surface: u32,
    pub on_surface_variant: u32,
    pub outline: u32,
    pub outline_variant: u32,
}

fn rgb(hex: u32) -> (f32, f32, f32) {
    (
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
    )
}

fn hex(r: f32, g: f32, b: f32) -> u32 {
    let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (c(r) << 16) | (c(g) << 8) | c(b)
}

fn hue_sat(hex_value: u32) -> (f32, f32) {
    let (r, g, b) = rgb(hex_value);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    if delta < f32::EPSILON {
        return (0.0, 0.0);
    }
    let hue = if max == r {
        60.0 * (((g - b) / delta) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let hue = if hue < 0.0 { hue + 360.0 } else { hue };
    let sat = if max <= 0.0 { 0.0 } else { delta / max };
    (hue, sat.clamp(0.0, 1.0))
}

fn hsl(hue: f32, sat: f32, light: f32) -> u32 {
    let h = hue.rem_euclid(360.0) / 60.0;
    let c = (1.0 - (2.0 * light - 1.0).abs()) * sat;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = light - c / 2.0;
    hex(r + m, g + m, b + m)
}

impl Palette {
    pub fn from_seed(seed: u32, dark: bool) -> Self {
        let (h, s) = hue_sat(seed);
        let s = s.clamp(0.32, 0.62);
        if dark {
            Self {
                primary: hsl(h, s, 0.76),
                on_primary: hsl(h, s * 0.8, 0.16),
                primary_container: hsl(h, s * 0.55, 0.28),
                on_primary_container: hsl(h, s * 0.45, 0.90),
                primary_hover: hsl(h, s, 0.82),
                primary_active: hsl(h, s, 0.70),
                secondary_container: hsl(h + 18.0, s * 0.35, 0.30),
                tertiary: hsl(h + 58.0, s * 0.55, 0.78),
                error: 0xFFB4AB,
                on_error: 0x690005,
                error_container: 0x93000A,
                on_error_container: 0xFFDAD6,
                success: 0x7EDB9B,
                warning: 0xE6C36A,
                background: hsl(h, 0.10, 0.08),
                surface: hsl(h, 0.10, 0.08),
                surface_container_lowest: hsl(h, 0.10, 0.05),
                surface_container_low: hsl(h, 0.10, 0.11),
                surface_container: hsl(h, 0.10, 0.14),
                surface_container_high: hsl(h, 0.10, 0.18),
                surface_container_highest: hsl(h, 0.10, 0.22),
                on_surface: hsl(h, 0.06, 0.92),
                on_surface_variant: hsl(h, 0.08, 0.78),
                outline: hsl(h, 0.08, 0.58),
                outline_variant: hsl(h, 0.08, 0.28),
            }
        } else {
            Self {
                primary: hsl(h, s, 0.40),
                on_primary: 0xFFFFFF,
                primary_container: hsl(h, s * 0.50, 0.90),
                on_primary_container: hsl(h, s * 0.70, 0.16),
                primary_hover: hsl(h, s, 0.34),
                primary_active: hsl(h, s, 0.29),
                secondary_container: hsl(h + 18.0, s * 0.35, 0.88),
                tertiary: hsl(h + 58.0, s * 0.45, 0.38),
                error: 0xBA1A1A,
                on_error: 0xFFFFFF,
                error_container: 0xFFDAD6,
                on_error_container: 0x410002,
                success: 0x2E6B45,
                warning: 0x7A5900,
                background: hsl(h, 0.18, 0.98),
                surface: hsl(h, 0.18, 0.98),
                surface_container_lowest: hsl(h, 0.12, 1.0),
                surface_container_low: hsl(h, 0.16, 0.96),
                surface_container: hsl(h, 0.16, 0.93),
                surface_container_high: hsl(h, 0.16, 0.90),
                surface_container_highest: hsl(h, 0.16, 0.87),
                on_surface: hsl(h, 0.10, 0.12),
                on_surface_variant: hsl(h, 0.10, 0.28),
                outline: hsl(h, 0.10, 0.46),
                outline_variant: hsl(h, 0.12, 0.76),
            }
        }
    }
}

thread_local! {
    static ACTIVE: Cell<Option<Palette>> = const { Cell::new(None) };
}

pub fn set_active(palette: Palette) {
    ACTIVE.with(|cell| cell.set(Some(palette)));
}

pub fn active() -> Palette {
    ACTIVE.with(|cell| {
        cell.get()
            .unwrap_or_else(|| Palette::from_seed(DEFAULT_SEED, false))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_scheme_changes_and_keeps_contrast_order() {
        let green = Palette::from_seed(DEFAULT_SEED, false);
        let blue = Palette::from_seed(0x2F5FB8, false);
        assert_ne!(green.primary, blue.primary);
        assert_eq!(green.on_primary, 0xFFFFFF);
        let dark = Palette::from_seed(DEFAULT_SEED, true);
        assert!(dark.on_surface != dark.surface);
        assert!(dark.surface_container_lowest != dark.surface_container_highest);
        assert_eq!(RADIUS, 12.0);
    }
}
