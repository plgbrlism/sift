//! Material Design 2 tokens for the Linux GPUI gallery.
//! Values follow the Material Design 2 baseline light palette and 4dp grid.

pub const PRIMARY: u32 = 0x6200EE;
pub const PRIMARY_VARIANT: u32 = 0x3700B3;
pub const SECONDARY: u32 = 0x03DAC6;
pub const SECONDARY_VARIANT: u32 = 0x018786;
pub const BACKGROUND: u32 = 0xFAFAFA;
pub const SURFACE: u32 = 0xFFFFFF;
pub const ERROR: u32 = 0xB00020;
pub const ON_PRIMARY: u32 = 0xFFFFFF;
pub const ON_SECONDARY: u32 = 0x000000;
pub const ON_BACKGROUND: u32 = 0x212121;
pub const ON_SURFACE: u32 = 0x212121;
pub const ON_ERROR: u32 = 0xFFFFFF;
pub const MUTED_TEXT: u32 = 0x757575;
pub const DIVIDER: u32 = 0xE0E0E0;
pub const SURFACE_VARIANT: u32 = 0xF5F5F5;
pub const THUMB_PLACEHOLDER: u32 = 0xEEEEEE;
pub const ON_PRIMARY_LIGHT: u32 = 0xD1C4E9;

pub const RADIUS: f32 = 4.0;
pub const TAB_HEIGHT: f32 = 48.0;
pub const APP_BAR_HEIGHT: f32 = 64.0;
pub const GRID_PADDING: f32 = 20.0;
pub const GRID_GAP: f32 = 16.0;
pub const ROW_HEIGHT: f32 = 192.0;
pub const TILE_HEIGHT: f32 = 180.0;
pub const MIN_TILE_WIDTH: f32 = 168.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md2_light_palette_values() {
        assert_eq!(PRIMARY, 0x6200EE);
        assert_eq!(PRIMARY_VARIANT, 0x3700B3);
        assert_eq!(SECONDARY, 0x03DAC6);
        assert_eq!(ERROR, 0xB00020);
        assert_eq!(RADIUS, 4.0);
    }
}
