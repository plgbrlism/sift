//! Background thumbnail cache for the GPUI grid. Linux target only.

use image::codecs::jpeg::JpegEncoder;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

struct Request {
    src: PathBuf,
    dst: PathBuf,
    size: u32,
}

#[derive(Clone)]
pub struct ThumbnailStore {
    cache_dir: PathBuf,
    tx: Sender<Request>,
    large_tx: Sender<Request>,
    requested: Arc<Mutex<HashSet<PathBuf>>>,
    failed: Arc<Mutex<HashSet<PathBuf>>>,
    completed: Arc<Mutex<Vec<()>>>,
    dimensions: Arc<Mutex<HashMap<PathBuf, (u32, u32)>>>,
}

impl ThumbnailStore {
    pub fn new(cache_dir: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<Request>();
        let (large_tx, large_rx) = mpsc::channel::<Request>();
        let requested = Arc::new(Mutex::new(HashSet::new()));
        let failed = Arc::new(Mutex::new(HashSet::new()));
        let completed = Arc::new(Mutex::new(Vec::new()));
        let dimensions = Arc::new(Mutex::new(HashMap::new()));
        let spawn_worker = |name: String, rx: Arc<Mutex<mpsc::Receiver<Request>>>| {
            let requested = requested.clone();
            let failed = failed.clone();
            let completed = completed.clone();
            let dimensions = dimensions.clone();
            let _ = std::thread::Builder::new().name(name).spawn(move || {
                loop {
                    let request = {
                        let guard = rx.lock().unwrap_or_else(|e| e.into_inner());
                        guard.recv()
                    };
                    let Ok(request) = request else {
                        break;
                    };
                    let result = make_thumbnail(&request.src, &request.dst, request.size);
                    if let Some(dims) = result {
                        dimensions
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(request.src.clone(), dims);
                    } else {
                        failed
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(request.dst.clone());
                    }
                    requested
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&request.dst);
                    completed.lock().unwrap_or_else(|e| e.into_inner()).push(());
                }
            });
        };
        let rx = Arc::new(Mutex::new(rx));
        let large_rx = Arc::new(Mutex::new(large_rx));
        spawn_worker("sift-thumb-0".into(), rx.clone());
        spawn_worker("sift-thumb-1".into(), rx);
        spawn_worker("sift-thumb-large".into(), large_rx);
        Self {
            cache_dir: cache_dir.join("thumbs"),
            tx,
            large_tx,
            requested,
            failed,
            completed,
            dimensions,
        }
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    /// Return a ready thumbnail path, or queue one and return None.
    /// Sizes above 512 px use the large-image worker for expanded grid tiles.
    pub fn thumbnail(&self, src: &Path, size: u32) -> Option<PathBuf> {
        let dst = self.thumbnail_path(src, size)?;
        if dst.is_file() {
            return Some(dst);
        }
        if self
            .failed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(&dst)
        {
            return Some(src.to_path_buf());
        }
        let mut requested = self.requested.lock().unwrap_or_else(|e| e.into_inner());
        if requested.insert(dst.clone()) {
            let _ = fs::create_dir_all(&self.cache_dir);
            let sender = if size > 512 { &self.large_tx } else { &self.tx };
            let _ = sender.send(Request {
                src: src.to_path_buf(),
                dst,
                size,
            });
        }
        None
    }

    pub fn thumbnail_path(&self, src: &Path, size: u32) -> Option<PathBuf> {
        let meta = fs::metadata(src).ok()?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let mut hasher = blake3::Hasher::new();
        hasher.update(src.as_os_str().as_encoded_bytes());
        hasher.update(&meta.len().to_le_bytes());
        hasher.update(&modified.to_le_bytes());
        hasher.update(&size.to_le_bytes());
        let name = hasher.finalize().to_hex();
        Some(self.cache_dir.join(format!("{}-{size}.jpg", &name[..24])))
    }

    pub fn dimensions(&self, src: &Path) -> Option<(u32, u32)> {
        self.dimensions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(src)
            .copied()
    }

    pub fn take_completed(&self) -> usize {
        let mut guard = self.completed.lock().unwrap_or_else(|e| e.into_inner());
        let count = guard.len();
        guard.clear();
        count
    }
}

fn make_thumbnail(src: &Path, dst: &Path, size: u32) -> Option<(u32, u32)> {
    let video_frame = if src
        .extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|ext| crate::library::is_video_ext(&ext))
    {
        let frame = dst.with_extension(format!("src-{}.jpg", std::process::id()));
        let ok = Command::new("ffmpeg")
            .args(["-v", "error", "-ss", "0.5", "-i"])
            .arg(src)
            .args(["-frames:v", "1", "-y"])
            .arg(&frame)
            .status()
            .is_ok_and(|status| status.success());
        if !ok {
            let _ = fs::remove_file(&frame);
            return None;
        }
        Some(frame)
    } else {
        None
    };
    let source = video_frame.as_deref().unwrap_or(src);
    let image = sift_core::signature::load_image(source).ok();
    if let Some(frame) = video_frame {
        let _ = fs::remove_file(frame);
    }
    let image = image?;
    let dims = (image.width(), image.height());
    let thumb = image.thumbnail(size, size);
    let tmp = dst.with_extension(format!("tmp-{}", std::process::id()));
    let file = File::create(&tmp).ok()?;
    let mut file = file;
    let ok = {
        let mut encoder = JpegEncoder::new_with_quality(&mut file, 82);
        encoder.encode_image(&thumb).is_ok()
    };
    drop(file);
    if ok && fs::rename(&tmp, dst).is_ok() {
        Some(dims)
    } else {
        let _ = fs::remove_file(&tmp);
        None
    }
}

#[cfg(test)]
pub(crate) fn test_png(path: &Path) {
    let image = image::RgbImage::from_fn(32, 32, |x, y| image::Rgb([x as u8 * 8, y as u8 * 8, 80]));
    image.save(path).unwrap();
}

#[cfg(test)]
pub(crate) fn test_store(tag: &str) -> (PathBuf, ThumbnailStore) {
    let nanos = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "sift-gpui-thumbs-{tag}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    let store = ThumbnailStore::new(dir.join("cache"));
    (dir, store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn cache_key_changes_with_size_and_generates_thumbnail() {
        let (dir, store) = test_store("generate");
        let src = dir.join("image.png");
        test_png(&src);
        let small = store.thumbnail_path(&src, 128).unwrap();
        let large = store.thumbnail_path(&src, 1024).unwrap();
        assert_ne!(small, large);
        assert_eq!(store.thumbnail(&src, 128), None);
        assert_eq!(store.thumbnail(&src, 1024), None);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let small_ready = store.thumbnail(&src, 128).is_some();
            let large_ready = store.thumbnail(&src, 1024).is_some();
            if small_ready && large_ready {
                break;
            }
            assert!(Instant::now() < deadline, "thumbnails did not finish");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(small.is_file());
        assert!(large.is_file());
        assert_eq!(store.dimensions(&src), Some((32, 32)));
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut completed = 0;
        let completed = loop {
            completed += store.take_completed();
            if completed >= 2 {
                break true;
            }
            if Instant::now() >= deadline {
                break false;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(completed, "workers did not report completion");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_source_returns_none() {
        let (dir, store) = test_store("missing");
        assert!(
            store
                .thumbnail_path(Path::new("/no/such/image.jpg"), 128)
                .is_none()
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
