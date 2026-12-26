use crate::design::DEFAULT_SEED;
use crate::model::Screen;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeSetting {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeSetting {
    pub fn label(self) -> &'static str {
        match self {
            ThemeSetting::System => "System",
            ThemeSetting::Light => "Light",
            ThemeSetting::Dark => "Dark",
        }
    }

    pub fn next(self) -> Self {
        match self {
            ThemeSetting::System => ThemeSetting::Light,
            ThemeSetting::Light => ThemeSetting::Dark,
            ThemeSetting::Dark => ThemeSetting::System,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileDensity {
    Small,
    #[default]
    Medium,
    Large,
}

impl TileDensity {
    pub const ALL: [TileDensity; 3] = [TileDensity::Small, TileDensity::Medium, TileDensity::Large];

    pub fn label(self) -> &'static str {
        match self {
            TileDensity::Small => "Small",
            TileDensity::Medium => "Medium",
            TileDensity::Large => "Large",
        }
    }

    pub fn base_width(self) -> f32 {
        match self {
            TileDensity::Small => 136.0,
            TileDensity::Medium => 176.0,
            TileDensity::Large => 224.0,
        }
    }

    pub fn next(self) -> Self {
        match self {
            TileDensity::Small => TileDensity::Medium,
            TileDensity::Medium => TileDensity::Large,
            TileDensity::Large => TileDensity::Large,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            TileDensity::Small => TileDensity::Small,
            TileDensity::Medium => TileDensity::Small,
            TileDensity::Large => TileDensity::Medium,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub theme: ThemeSetting,
    pub seed_color: u32,
    pub tile_density: TileDensity,
    pub last_screen: Screen,
    pub library_root: Option<PathBuf>,
    pub out_dir: Option<PathBuf>,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: ThemeSetting::System,
            seed_color: DEFAULT_SEED,
            tile_density: TileDensity::Medium,
            last_screen: Screen::Library,
            library_root: None,
            out_dir: None,
        }
    }
}

impl UiSettings {
    pub fn sanitize(mut self) -> Self {
        self.seed_color &= 0xff_ffff;
        self
    }

    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<UiSettings>(&text).ok())
            .unwrap_or_default()
            .sanitize()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp: PathBuf = path.with_extension(format!("tmp-{}", std::process::id()));
        fs::write(&tmp, format!("{body}\n"))?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "sift-ui-settings-{tag}-{}-{nanos}.json",
            std::process::id()
        ))
    }

    #[test]
    fn defaults_and_old_fields() {
        let s = UiSettings::default();
        assert_eq!(s.theme, ThemeSetting::System);
        assert_eq!(s.seed_color, DEFAULT_SEED);
        assert!(s.library_root.is_none());
        assert!(s.out_dir.is_none());
        let old = r#"{"sidebar_width":280.0,"theme":"dark","details_open":false}"#;
        let loaded: UiSettings = serde_json::from_str(old).unwrap();
        assert_eq!(loaded.theme, ThemeSetting::Dark);
        assert_eq!(loaded.last_screen, Screen::Library);
        let bad = UiSettings {
            seed_color: 0xff12_3456,
            ..Default::default()
        }
        .sanitize();
        assert_eq!(bad.seed_color, 0x12_3456);
    }

    #[test]
    fn roundtrip_save_and_load() {
        let path = temp_path("roundtrip");
        let settings = UiSettings {
            theme: ThemeSetting::Dark,
            seed_color: 0x2F5FB8,
            tile_density: TileDensity::Large,
            last_screen: Screen::History,
            library_root: Some(PathBuf::from("/photos")),
            out_dir: Some(PathBuf::from("/out")),
        };
        settings.save(&path).unwrap();
        let loaded = UiSettings::load(&path);
        assert_eq!(loaded, settings);
        let _ = fs::remove_file(&path);
        assert_eq!(
            UiSettings::load(Path::new("/no/such/settings.json")),
            UiSettings::default()
        );
    }

    #[test]
    fn theme_and_density_cycles() {
        assert_eq!(ThemeSetting::System.next(), ThemeSetting::Light);
        assert_eq!(ThemeSetting::Dark.next(), ThemeSetting::System);
        assert_eq!(TileDensity::Small.next(), TileDensity::Medium);
        assert_eq!(TileDensity::Large.next(), TileDensity::Large);
        assert_eq!(TileDensity::Small.prev(), TileDensity::Small);
    }
}
