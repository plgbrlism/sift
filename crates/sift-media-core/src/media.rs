#![allow(non_upper_case_globals)]
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Image,
    Video,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Image => "image",
            Kind::Video => "video",
        }
    }
}

// extensions with working decoders in batch 1; raw stays out
pub const image_exts: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "heic", "gif", "bmp", "tiff", "tif", "avif",
];

pub const video_exts: &[&str] = &["mp4", "mov", "mkv", "webm", "m4v"];

pub fn extension(path: &std::path::Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
}

pub fn classify_ext(ext: &str) -> Option<Kind> {
    let ext = ext.to_ascii_lowercase();
    if image_exts.contains(&ext.as_str()) {
        Some(Kind::Image)
    } else if video_exts.contains(&ext.as_str()) {
        Some(Kind::Video)
    } else {
        None
    }
}

pub fn classify_path(path: &std::path::Path) -> Option<(String, Kind)> {
    let ext = extension(path)?;
    classify_ext(&ext).map(|kind| (ext, kind))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn classifies_media_extensions() {
        assert_eq!(
            classify_path(Path::new("a.JPG")),
            Some(("jpg".into(), Kind::Image))
        );
        assert_eq!(
            classify_path(Path::new("a.heic")),
            Some(("heic".into(), Kind::Image))
        );
        assert_eq!(
            classify_path(Path::new("a.MOV")),
            Some(("mov".into(), Kind::Video))
        );
        assert_eq!(classify_path(Path::new("a.txt")), None);
        assert_eq!(classify_path(Path::new("noext")), None);
    }
}
