//! Material Design 3 color roles from seed #4A7C59, with MD2 layout discipline:
//! 8px spacing, 4px corners, and three elevation levels.

pub const SEED: u32 = 0x4A7C59;

pub const PRIMARY: u32 = 0x3F7350;
pub const ON_PRIMARY: u32 = 0xFFFFFF;
pub const PRIMARY_CONTAINER: u32 = 0xD5F5DD;
pub const ON_PRIMARY_CONTAINER: u32 = 0x00210F;
pub const PRIMARY_HOVER: u32 = 0x356445;
pub const PRIMARY_ACTIVE: u32 = 0x2C563B;

pub const SECONDARY: u32 = 0x506350;
pub const ON_SECONDARY: u32 = 0xFFFFFF;
pub const SECONDARY_CONTAINER: u32 = 0xD3E8D1;
pub const ON_SECONDARY_CONTAINER: u32 = 0x0E1F10;

pub const TERTIARY: u32 = 0x3B6470;
pub const ON_TERTIARY: u32 = 0xFFFFFF;
pub const TERTIARY_CONTAINER: u32 = 0xBFE9F7;
pub const ON_TERTIARY_CONTAINER: u32 = 0x001F27;

pub const ERROR: u32 = 0xBA1A1A;
pub const ON_ERROR: u32 = 0xFFFFFF;
pub const ERROR_CONTAINER: u32 = 0xFFDAD6;
pub const ON_ERROR_CONTAINER: u32 = 0x410002;

pub const BACKGROUND: u32 = 0xF7FBF6;
pub const ON_BACKGROUND: u32 = 0x171D18;
pub const SURFACE: u32 = 0xF7FBF6;
pub const SURFACE_DIM: u32 = 0xD8DDD8;
pub const SURFACE_BRIGHT: u32 = 0xF7FBF6;
pub const SURFACE_CONTAINER_LOWEST: u32 = 0xFFFFFF;
pub const SURFACE_CONTAINER_LOW: u32 = 0xF1F5F0;
pub const SURFACE_CONTAINER: u32 = 0xEBF0EB;
pub const SURFACE_CONTAINER_HIGH: u32 = 0xE5EAE5;
pub const SURFACE_CONTAINER_HIGHEST: u32 = 0xE0E4DF;
pub const ON_SURFACE: u32 = 0x171D18;
pub const ON_SURFACE_VARIANT: u32 = 0x404942;
pub const OUTLINE: u32 = 0x707971;
pub const OUTLINE_VARIANT: u32 = 0xC0C9BF;

pub const SUCCESS: u32 = 0x2E6B45;
pub const WARNING: u32 = 0x7A5900;

pub const RADIUS: f32 = 4.0;
pub const SPACING: f32 = 8.0;
pub const SIDEBAR_WIDTH: f32 = 216.0;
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
        assert_eq!(PRIMARY, 0x3F7350);
        assert_eq!(ON_PRIMARY, 0xFFFFFF);
        assert_eq!(ERROR, 0xBA1A1A);
        assert_eq!(RADIUS, 4.0);
        assert_eq!(SPACING, 8.0);
    }
}
