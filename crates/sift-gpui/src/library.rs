use std::path::{Path, PathBuf};

pub const DEFAULT_LIMIT: usize = 10_000;
const IMAGE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "avif",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaItem {
    pub path: PathBuf,
    pub name: String,
    pub ext: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    pub root: PathBuf,
    pub items: Vec<MediaItem>,
    pub total_found: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaFilter {
    #[default]
    All,
    Jpg,
    Png,
    Webp,
}

impl MediaFilter {
    pub const ALL: [MediaFilter; 4] = [
        MediaFilter::All,
        MediaFilter::Jpg,
        MediaFilter::Png,
        MediaFilter::Webp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MediaFilter::All => "ALL",
            MediaFilter::Jpg => "JPG",
            MediaFilter::Png => "PNG",
            MediaFilter::Webp => "WEBP",
        }
    }

    fn matches(self, ext: &str) -> bool {
        match self {
            MediaFilter::All => true,
            MediaFilter::Jpg => ext == "jpg" || ext == "jpeg",
            MediaFilter::Png => ext == "png",
            MediaFilter::Webp => ext == "webp",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    pub root: PathBuf,
    pub limit: usize,
}

pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut root: Option<PathBuf> = None;
    let mut limit = DEFAULT_LIMIT;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--help" | "-h" => return Err("usage: sift-gpui [--limit N] [--root DIR] [DIR]".into()),
            "--root" => {
                let value = iter.next().ok_or("--root requires a directory")?;
                root = Some(PathBuf::from(value));
            }
            "--limit" => {
                let value = iter.next().ok_or("--limit requires a number")?;
                limit = value
                    .parse::<usize>()
                    .map_err(|_| "invalid --limit value")?;
                if limit == 0 {
                    return Err("--limit must be > 0".into());
                }
            }
            other if other.starts_with("--") => return Err(format!("unknown flag {other}")),
            other => {
                if root.is_some() {
                    return Err("multiple input directories provided".into());
                }
                root = Some(PathBuf::from(other));
            }
        }
    }
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    let root = root.canonicalize().unwrap_or(root);
    Ok(Args { root, limit })
}

pub fn scan_media(root: &Path, limit: usize) -> Result<Library, String> {
    if !root.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    let mut paths: Vec<PathBuf> = walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| entry.into_path())
        .filter(|path| is_supported_image(path))
        .collect();
    paths.sort();
    let total_found = paths.len();
    paths.truncate(limit);
    let items = paths
        .into_iter()
        .map(|path| {
            let ext = path
                .extension()
                .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            MediaItem { path, name, ext }
        })
        .collect();
    Ok(Library {
        root: root.to_path_buf(),
        items,
        total_found,
    })
}

pub fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|ext| IMAGE_EXTENSIONS.contains(&ext.as_str()))
}

pub fn filtered_indices(items: &[MediaItem], filter: MediaFilter) -> Vec<usize> {
    filtered_indices_query(items, filter, "")
}

pub fn filtered_indices_query(items: &[MediaItem], filter: MediaFilter, query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            filter.matches(&item.ext)
                && (query.is_empty() || item.name.to_ascii_lowercase().contains(&query))
        })
        .map(|(index, _)| index)
        .collect()
}

pub fn grid_columns(viewport_width: f32) -> usize {
    grid_columns_for(viewport_width, crate::design::MIN_TILE_WIDTH)
}

pub fn grid_columns_for(viewport_width: f32, min_tile_width: f32) -> usize {
    let usable = (viewport_width - 2.0 * crate::design::GRID_PADDING).max(0.0);
    let columns = ((usable + crate::design::GRID_GAP)
        / (min_tile_width.max(64.0) + crate::design::GRID_GAP))
        .floor() as usize;
    columns.clamp(2, 8)
}

pub fn grid_rows(item_count: usize, columns: usize) -> usize {
    item_count.div_ceil(columns.max(1))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BentoTile {
    pub item_index: usize,
    pub col: usize,
    pub span: usize,
}

fn bento_even_capacity(columns: usize) -> usize {
    if columns <= 2 { 1 } else { columns - 1 }
}

fn bento_pair_items(columns: usize) -> usize {
    bento_even_capacity(columns) + columns.max(1)
}

pub fn bento_row_count(item_count: usize, columns: usize) -> usize {
    let columns = columns.clamp(2, 8);
    let pairs = item_count / bento_pair_items(columns);
    let mut rows = pairs * 2;
    let mut remaining = item_count % bento_pair_items(columns);
    if remaining > 0 {
        rows += 1;
        remaining = remaining.saturating_sub(bento_even_capacity(columns));
        if remaining > 0 {
            rows += 1;
        }
    }
    rows
}

pub fn bento_row_start(row_index: usize, columns: usize) -> usize {
    let columns = columns.clamp(2, 8);
    let pairs = row_index / 2;
    let extra = if row_index % 2 == 1 {
        bento_even_capacity(columns)
    } else {
        0
    };
    pairs * bento_pair_items(columns) + extra
}

pub fn bento_row_tiles(item_count: usize, columns: usize, row_index: usize) -> Vec<BentoTile> {
    let columns = columns.clamp(2, 8);
    let start = bento_row_start(row_index, columns);
    if start >= item_count {
        return Vec::new();
    }
    let capacity = if row_index % 2 == 0 {
        bento_even_capacity(columns)
    } else {
        columns
    };
    let count = capacity.min(item_count - start);
    let mut tiles = Vec::with_capacity(count);
    let mut col = 0usize;
    for offset in 0..count {
        let remaining_cols = columns - col;
        let wants_wide = row_index % 2 == 0 && offset == 0 && columns >= 2;
        let span = if wants_wide && remaining_cols >= 2 {
            2
        } else {
            1
        };
        tiles.push(BentoTile {
            item_index: start + offset,
            col,
            span,
        });
        col += span;
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-gpui-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_root_and_limit_flags() {
        let args = parse_args([
            "--limit".into(),
            "42".into(),
            "--root".into(),
            "/tmp".into(),
        ])
        .unwrap();
        assert_eq!(args.limit, 42);
        assert!(args.root.ends_with("tmp"));
        assert!(parse_args(["--limit".into(), "0".into()]).is_err());
        assert!(parse_args(["--bogus".into()]).is_err());
    }

    #[test]
    fn scans_supported_images_sorted_with_total_and_limit() {
        let dir = tmpdir("scan");
        std::fs::write(dir.join("b.JPG"), b"x").unwrap();
        std::fs::write(dir.join("a.png"), b"x").unwrap();
        std::fs::write(dir.join("c.webp"), b"x").unwrap();
        std::fs::write(dir.join("note.txt"), b"x").unwrap();
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("d.jpeg"), b"x").unwrap();

        let library = scan_media(&dir, 3).unwrap();
        assert_eq!(library.total_found, 4);
        assert_eq!(library.items.len(), 3);
        let names: Vec<&str> = library.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["a.png", "b.JPG", "c.webp"]);
        assert_eq!(library.items[1].ext, "jpg");

        let filtered = filtered_indices(&library.items, MediaFilter::Jpg);
        assert_eq!(filtered, vec![1]);
        assert_eq!(filtered_indices(&library.items, MediaFilter::All).len(), 3);
        assert_eq!(
            filtered_indices_query(&library.items, MediaFilter::All, "WEB"),
            vec![2]
        );
        assert_eq!(
            filtered_indices_query(&library.items, MediaFilter::Jpg, "c."),
            Vec::<usize>::new()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn grid_is_virtualized_by_row_and_resizes_columns() {
        assert_eq!(grid_columns(1280.0), 6);
        assert_eq!(grid_columns(800.0), 4);
        assert_eq!(grid_columns(300.0), 2);
        assert_eq!(grid_columns(3000.0), 8);
        assert_eq!(grid_rows(10_000, 6), 1667);
        assert_eq!(grid_rows(0, 6), 0);
        assert_eq!(grid_rows(7, 0), 7);
    }

    #[test]
    fn bento_rows_cover_all_items_without_overlap() {
        for columns in 2..=8usize {
            for count in [0usize, 1, 2, 3, 7, 25, 1000] {
                let rows = bento_row_count(count, columns);
                let mut seen = Vec::new();
                for row in 0..rows {
                    let tiles = bento_row_tiles(count, columns, row);
                    let mut end = 0usize;
                    for tile in &tiles {
                        assert!(tile.col >= end, "tiles overlap at row {row}");
                        assert!(tile.span >= 1);
                        end = tile.col + tile.span;
                        assert!(end <= columns, "tile exceeds columns at row {row}");
                        seen.push(tile.item_index);
                    }
                }
                seen.sort_unstable();
                assert_eq!(seen, (0..count).collect::<Vec<_>>());
            }
        }
        assert_eq!(bento_row_tiles(15, 5, 0).len(), 4);
        assert_eq!(bento_row_tiles(15, 5, 0)[0].span, 2);
        assert_eq!(bento_row_tiles(15, 5, 1).len(), 5);
        assert_eq!(bento_row_tiles(9, 2, 0).len(), 1);
        assert_eq!(bento_row_tiles(9, 2, 0)[0].span, 2);
        assert_eq!(bento_row_tiles(9, 2, 1).len(), 2);
        assert_eq!(bento_row_count(10_000, 5), 2223);
    }

    #[test]
    fn density_changes_column_count() {
        let dense = grid_columns_for(1200.0, 136.0);
        let large = grid_columns_for(1200.0, 224.0);
        assert!(dense > large);
    }
}
