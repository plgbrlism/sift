//! Material Design 3 color roles from seed #4A7C59 with MD2 layout discipline.

use std::cell::Cell;

pub const SEED: u32 = 0x4A7C59;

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

impl Palette {
    pub const fn light() -> Self {
        Self {
            primary: 0x3F7350,
            on_primary: 0xFFFFFF,
            primary_container: 0xD5F5DD,
            on_primary_container: 0x00210F,
            primary_hover: 0x356445,
            primary_active: 0x2C563B,
            secondary_container: 0xD3E8D1,
            tertiary: 0x3B6470,
            error: 0xBA1A1A,
            on_error: 0xFFFFFF,
            error_container: 0xFFDAD6,
            on_error_container: 0x410002,
            success: 0x2E6B45,
            warning: 0x7A5900,
            background: 0xF7FBF6,
            surface: 0xF7FBF6,
            surface_container_lowest: 0xFFFFFF,
            surface_container_low: 0xF1F5F0,
            surface_container: 0xEBF0EB,
            surface_container_high: 0xE5EAE5,
            surface_container_highest: 0xE0E4DF,
            on_surface: 0x171D18,
            on_surface_variant: 0x404942,
            outline: 0x707971,
            outline_variant: 0xC0C9BF,
        }
    }

    pub const fn dark() -> Self {
        Self {
            primary: 0x8BD5A2,
            on_primary: 0x00391D,
            primary_container: 0x205234,
            on_primary_container: 0xA8F0BD,
            primary_hover: 0xA4E6B8,
            primary_active: 0x74C48E,
            secondary_container: 0x364B38,
            tertiary: 0xA3CEDA,
            error: 0xFFB4AB,
            on_error: 0x690005,
            error_container: 0x93000A,
            on_error_container: 0xFFDAD6,
            success: 0x7EDB9B,
            warning: 0xE6C36A,
            background: 0x0F1510,
            surface: 0x0F1510,
            surface_container_lowest: 0x0A0F0B,
            surface_container_low: 0x171D18,
            surface_container: 0x1B211C,
            surface_container_high: 0x252B26,
            surface_container_highest: 0x303631,
            on_surface: 0xDFE4DD,
            on_surface_variant: 0xBFC9BF,
            outline: 0x899388,
            outline_variant: 0x3F4941,
        }
    }
}

thread_local! {
    static ACTIVE: Cell<Palette> = const { Cell::new(Palette::light()) };
}

pub fn set_active(palette: Palette) {
    ACTIVE.with(|cell| cell.set(palette));
}

pub fn active() -> Palette {
    ACTIVE.with(|cell| cell.get())
}

pub const RADIUS: f32 = 4.0;
pub const SPACING: f32 = 8.0;
pub const SIDEBAR_WIDTH: f32 = 224.0;
pub const SIDEBAR_COLLAPSED_WIDTH: f32 = 56.0;
pub const HEADER_HEIGHT: f32 = 64.0;
pub const TAB_HEIGHT: f32 = 48.0;
pub const GRID_PADDING: f32 = 24.0;
pub const GRID_GAP: f32 = 16.0;
pub const ROW_HEIGHT: f32 = 192.0;
pub const TILE_HEIGHT: f32 = 176.0;
pub const MIN_TILE_WIDTH: f32 = 168.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md3_seed_scheme_values() {
        assert_eq!(SEED, 0x4A7C59);
        let light = Palette::light();
        let dark = Palette::dark();
        assert_eq!(light.primary, 0x3F7350);
        assert_eq!(dark.primary, 0x8BD5A2);
        assert_eq!(light.on_surface, 0x171D18);
        assert_eq!(dark.on_surface, 0xDFE4DD);
        assert_eq!(RADIUS, 4.0);
        assert_eq!(SPACING, 8.0);
    }
}
