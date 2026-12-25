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
    pub sidebar_open: bool,
    pub sidebar_width: f32,
    pub tile_density: TileDensity,
    pub details_open: bool,
    pub last_screen: Screen,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: ThemeSetting::System,
            sidebar_open: true,
            sidebar_width: 216.0,
            tile_density: TileDensity::Medium,
            details_open: true,
            last_screen: Screen::Library,
        }
    }
}

impl UiSettings {
    pub fn sanitize(mut self) -> Self {
        if !self.sidebar_width.is_finite() {
            self.sidebar_width = 216.0;
        }
        self.sidebar_width = self.sidebar_width.clamp(184.0, 304.0);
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
    fn defaults_and_sanitize_limits() {
        let s = UiSettings::default();
        assert_eq!(s.theme, ThemeSetting::System);
        assert!(s.sidebar_open);
        assert!(s.details_open);
        let bad = UiSettings {
            sidebar_width: 10.0,
            ..Default::default()
        }
        .sanitize();
        assert_eq!(bad.sidebar_width, 184.0);
        let nan = UiSettings {
            sidebar_width: f32::NAN,
            ..Default::default()
        }
        .sanitize();
        assert_eq!(nan.sidebar_width, 216.0);
    }

    #[test]
    fn roundtrip_save_and_load() {
        let path = temp_path("roundtrip");
        let settings = UiSettings {
            theme: ThemeSetting::Dark,
            sidebar_open: false,
            sidebar_width: 260.0,
            tile_density: TileDensity::Large,
            details_open: false,
            last_screen: Screen::History,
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
