use std::path::{Path, PathBuf};

pub const DEFAULT_LIMIT: usize = 10_000;
const IMAGE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "avif",
];
const VIDEO_EXTENSIONS: &[&str] = &["mp4", "mov", "mkv", "webm", "m4v", "avi", "3gp"];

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
    Video,
}

impl MediaFilter {
    pub const ALL: [MediaFilter; 4] = [
        MediaFilter::All,
        MediaFilter::Jpg,
        MediaFilter::Png,
        MediaFilter::Video,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MediaFilter::All => "All",
            MediaFilter::Jpg => "JPG",
            MediaFilter::Png => "PNG",
            MediaFilter::Video => "Video",
        }
    }

    fn matches(self, ext: &str) -> bool {
        match self {
            MediaFilter::All => true,
            MediaFilter::Jpg => ext == "jpg" || ext == "jpeg",
            MediaFilter::Png => ext == "png",
            MediaFilter::Video => is_video_ext(ext),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    pub root: Option<PathBuf>,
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
    let root = root.map(|path| path.canonicalize().unwrap_or(path));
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
        .filter(|path| is_supported_media(path))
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

pub fn is_video_ext(ext: &str) -> bool {
    VIDEO_EXTENSIONS.contains(&ext)
}

pub fn is_supported_media(path: &Path) -> bool {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|ext| {
            IMAGE_EXTENSIONS.contains(&ext.as_str()) || VIDEO_EXTENSIONS.contains(&ext.as_str())
        })
}

#[cfg(target_os = "linux")]
pub fn probe_image_dimensions(path: &Path) -> Option<(u32, u32)> {
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    reader.into_dimensions().ok()
}

#[cfg(not(target_os = "linux"))]
pub fn probe_image_dimensions(_path: &Path) -> Option<(u32, u32)> {
    None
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
    pub row: usize,
    pub cols: usize,
    pub rows: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BentoBand {
    pub rows: usize,
    pub tiles: Vec<BentoTile>,
}

struct SplitRng(u64);

impl SplitRng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

fn split_row(
    rng: &mut SplitRng,
    out: &mut Vec<(usize, usize, usize, usize)>,
    x: usize,
    y: usize,
    w: usize,
) {
    if w <= 2 {
        out.push((x, y, w, 1));
        return;
    }
    let left = if rng.next().is_multiple_of(2) { 2 } else { 1 };
    out.push((x, y, left, 1));
    split_row(rng, out, x + left, y, w - left);
}

fn split_rect(
    rng: &mut SplitRng,
    out: &mut Vec<(usize, usize, usize, usize)>,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) {
    if w <= 2 && h <= 2 {
        if w == 2 && h == 2 {
            match rng.next() % 3 {
                0 => out.push((x, y, 2, 2)),
                1 => {
                    out.push((x, y, 2, 1));
                    out.push((x, y + 1, 2, 1));
                }
                _ => {
                    out.push((x, y, 1, 2));
                    out.push((x + 1, y, 1, 2));
                }
            }
        } else {
            out.push((x, y, w, h));
        }
        return;
    }
    if h == 1 {
        split_row(rng, out, x, y, w);
        return;
    }
    if h == 2 && w > 2 {
        if rng.next() % 3 == 0 {
            split_row(rng, out, x, y, w);
            split_row(rng, out, x, y + 1, w);
        } else {
            let left = if rng.next().is_multiple_of(2) { 2 } else { 1 };
            split_rect(rng, out, x, y, left, 2);
            split_rect(rng, out, x + left, y, w - left, 2);
        }
        return;
    }
    split_row(rng, out, x, y, w);
    split_row(rng, out, x, y + 1, w);
}

fn band_specs(columns: usize, band_index: usize) -> Vec<(usize, usize, usize, usize)> {
    let seed = 0x9E37_79B9_7F4A_7C15
        ^ (band_index as u64 + 1).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ columns as u64;
    let mut rng = SplitRng(seed);
    let mut specs = Vec::new();
    split_rect(&mut rng, &mut specs, 0, 0, columns, 2);
    specs.sort_by_key(|(x, y, _, _)| (*y, *x));
    specs
}

/// Pack items into fixed two-row bento bands with a stable, mixed tile pattern.
pub fn bento_bands(item_count: usize, columns: usize) -> Vec<BentoBand> {
    pack_bands(columns.clamp(2, 8), 0, 0, item_count)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExpandedTile {
    pub item_index: usize,
    pub cols: usize,
    pub rows: usize,
}

/// Return a human-readable orientation for an image aspect ratio.
pub fn aspect_orientation(aspect: f32) -> &'static str {
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        1.0
    };
    if aspect >= 1.1 {
        "Landscape"
    } else if aspect <= 0.91 {
        "Portrait"
    } else {
        "Square"
    }
}

/// Pick an expanded tile span that fits the visible grid and follows the photo shape.
pub fn expanded_span_for_aspect(
    columns: usize,
    view_height: f32,
    cell: f32,
    gap: f32,
    aspect: Option<f32>,
) -> (usize, usize) {
    let columns = columns.clamp(2, 8);
    let cell = cell.max(1.0);
    let gap = gap.max(0.0);
    let usable_height = (view_height - 2.0 * crate::design::GRID_PADDING).max(cell + gap);
    let fit_rows = ((usable_height + gap) / (cell + gap)).floor() as usize;
    let max_rows = fit_rows.clamp(3, 5);
    let mut max_cols = columns.min(5);
    if columns > max_cols && columns - max_cols == 1 {
        max_cols = max_cols.saturating_sub(1).max(2);
    }
    let target = aspect
        .filter(|aspect| aspect.is_finite() && *aspect > 0.0)
        .unwrap_or(1.0)
        .clamp(0.4, 2.5);
    let class = match aspect_orientation(target) {
        "Landscape" => 1u8,
        "Portrait" => 2u8,
        _ => 0u8,
    };
    let mut oriented = Vec::new();
    let mut all = Vec::new();
    for cols in 2..=max_cols {
        for rows in 2..=max_rows {
            let ratio = cols as f32 / rows as f32;
            let error = (ratio / target).ln().abs();
            let entry = (cols, rows, error, cols * rows);
            all.push(entry);
            let matches = match class {
                1 => cols > rows,
                2 => rows > cols,
                _ => cols.abs_diff(rows) <= 1,
            };
            if matches {
                oriented.push(entry);
            }
        }
    }
    let pool = if oriented.is_empty() { &all } else { &oriented };
    const MAX_ASPECT_ERROR: f32 = 0.15;
    let within: Vec<_> = pool
        .iter()
        .copied()
        .filter(|entry| entry.2 <= MAX_ASPECT_ERROR)
        .collect();
    let choice = if !within.is_empty() {
        within
            .into_iter()
            .max_by(|a, b| a.3.cmp(&b.3).then_with(|| b.2.total_cmp(&a.2)))
    } else {
        pool.iter()
            .copied()
            .min_by(|a, b| a.2.total_cmp(&b.2).then_with(|| b.3.cmp(&a.3)))
    };
    choice
        .map(|entry| (entry.0, entry.1))
        .unwrap_or((max_cols.max(2), max_rows.max(2)))
}

/// Pick a neutral expanded span when image dimensions are unknown.
pub fn expanded_span(columns: usize, view_height: f32, cell: f32, gap: f32) -> (usize, usize) {
    expanded_span_for_aspect(columns, view_height, cell, gap, None)
}

/// Pack items into bento bands and anchor one expanded tile around its old center.
///
/// Bands before the expanded tile keep the normal layout. Neighbors fill free
/// strips beside the expanded tile, then continue in normal bands below.
pub fn bento_bands_expanded(
    item_count: usize,
    columns: usize,
    expanded: Option<ExpandedTile>,
) -> Vec<BentoBand> {
    let columns = columns.clamp(2, 8);
    let Some(expanded) = expanded.filter(|tile| tile.item_index < item_count) else {
        return bento_bands(item_count, columns);
    };
    let span_cols = expanded.cols.clamp(2, columns);
    let span_rows = expanded.rows.clamp(2, 8);
    let mut prefix = Vec::new();
    let mut next_item = 0usize;
    let mut band_index = 0usize;
    while next_item < item_count {
        let specs = band_specs(columns, band_index);
        if expanded.item_index < next_item + specs.len() {
            let offset = expanded.item_index - next_item;
            let (old_col, _old_row, old_cols, _old_rows) = specs[offset];
            let center_x = old_col as f32 + old_cols as f32 / 2.0;
            let max_col = columns - span_cols;
            let exp_col = (center_x - span_cols as f32 / 2.0)
                .round()
                .clamp(0.0, max_col as f32) as usize;

            let mut slots = Vec::new();
            if exp_col > 0 {
                slots.extend(strip_slots(exp_col, span_rows, 0, band_index, columns, 0));
            }
            let right_x = exp_col + span_cols;
            if right_x < columns {
                slots.extend(strip_slots(
                    columns - right_x,
                    span_rows,
                    right_x,
                    band_index,
                    columns,
                    1,
                ));
            }

            let mut remaining = (next_item..item_count)
                .filter(|&item| item != expanded.item_index)
                .peekable();
            let mut tiles = Vec::new();
            for (col, row, cols, rows) in slots {
                let Some(item_index) = remaining.next() else {
                    break;
                };
                tiles.push(BentoTile {
                    item_index,
                    col,
                    row,
                    cols,
                    rows,
                });
            }
            tiles.push(BentoTile {
                item_index: expanded.item_index,
                col: exp_col,
                row: 0,
                cols: span_cols,
                rows: span_rows,
            });
            let mut bands = prefix;
            bands.push(BentoBand {
                rows: span_rows,
                tiles,
            });
            let rest: Vec<usize> = remaining.collect();
            bands.extend(pack_items(columns, band_index + 1, &rest));
            return bands;
        }
        let take = specs.len().min(item_count - next_item);
        let tiles = specs
            .iter()
            .take(take)
            .enumerate()
            .map(|(offset, &(col, row, cols, rows))| BentoTile {
                item_index: next_item + offset,
                col,
                row,
                cols,
                rows,
            })
            .collect();
        prefix.push(BentoBand { rows: 2, tiles });
        next_item += take;
        band_index += 1;
    }
    prefix
}

fn strip_slots(
    width: usize,
    height: usize,
    x_offset: usize,
    band_index: usize,
    columns: usize,
    side: usize,
) -> Vec<(usize, usize, usize, usize)> {
    let mut slots = Vec::new();
    let mut y = 0usize;
    while y < height {
        if height - y >= 2 {
            let seed_index = band_index
                .wrapping_mul(4)
                .wrapping_add(side)
                .wrapping_add(y / 2);
            for (col, row, cols, rows) in band_specs(width, seed_index) {
                slots.push((col + x_offset, row + y, cols, rows));
            }
            y += 2;
        } else {
            let seed = 0xA076_1D64_78BD_642F
                ^ (band_index as u64).wrapping_mul(0xE703_7ED1_A0B4_28DB)
                ^ ((columns * 8 + side * 4 + y) as u64).wrapping_mul(0x8EBC_6AF0_9C88_C6E3);
            let mut rng = SplitRng(seed);
            let mut row_specs = Vec::new();
            split_row(&mut rng, &mut row_specs, 0, 0, width);
            for (col, row, cols, rows) in row_specs {
                slots.push((col + x_offset, row + y, cols, rows));
            }
            y += 1;
        }
    }
    slots
}

fn pack_items(columns: usize, mut band_index: usize, items: &[usize]) -> Vec<BentoBand> {
    let mut bands = Vec::new();
    let mut pos = 0usize;
    while pos < items.len() {
        let specs = band_specs(columns, band_index);
        let mut tiles = Vec::new();
        for (col, row, cols, rows) in specs {
            if pos >= items.len() {
                break;
            }
            tiles.push(BentoTile {
                item_index: items[pos],
                col,
                row,
                cols,
                rows,
            });
            pos += 1;
        }
        bands.push(BentoBand { rows: 2, tiles });
        band_index += 1;
    }
    bands
}

fn pack_bands(
    columns: usize,
    mut band_index: usize,
    mut next_item: usize,
    item_count: usize,
) -> Vec<BentoBand> {
    let mut bands = Vec::new();
    while next_item < item_count {
        let specs = band_specs(columns, band_index);
        let mut tiles = Vec::new();
        for (col, row, cols, rows) in specs.into_iter().take(item_count - next_item) {
            tiles.push(BentoTile {
                item_index: next_item + tiles.len(),
                col,
                row,
                cols,
                rows,
            });
        }
        next_item += tiles.len();
        bands.push(BentoBand { rows: 2, tiles });
        band_index += 1;
    }
    bands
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
        assert!(args.root.unwrap().ends_with("tmp"));
        assert!(parse_args(Vec::<String>::new()).unwrap().root.is_none());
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
    fn bento_bands_cover_cells_and_vary_shape() {
        for columns in 2..=8usize {
            let bands = bento_bands(60, columns);
            let mut shapes = std::collections::HashSet::new();
            let mut signatures = std::collections::HashSet::new();
            let mut seen = Vec::new();
            for (band_index, band) in bands.iter().enumerate() {
                assert_eq!(band.rows, 2);
                let mut occupied = vec![vec![false; columns]; band.rows];
                let mut signature = Vec::new();
                for tile in &band.tiles {
                    assert!(tile.col + tile.cols <= columns);
                    assert!(tile.row + tile.rows <= band.rows);
                    assert!(tile.cols >= 1 && tile.cols <= 2 && tile.rows >= 1 && tile.rows <= 2);
                    for row in occupied.iter_mut().skip(tile.row).take(tile.rows) {
                        for cell in row.iter_mut().skip(tile.col).take(tile.cols) {
                            assert!(!*cell, "overlap in band {band_index}");
                            *cell = true;
                        }
                    }
                    shapes.insert((tile.cols, tile.rows));
                    signature.push((tile.col, tile.row, tile.cols, tile.rows));
                    seen.push(tile.item_index);
                }
                signatures.insert(signature);
                let filled: usize = occupied.iter().flatten().filter(|v| **v).count();
                if band_index + 1 < bands.len() {
                    assert_eq!(filled, columns * 2, "hole in full band {band_index}");
                } else {
                    assert!(filled <= columns * 2);
                }
            }
            seen.sort_unstable();
            assert_eq!(seen, (0..60).collect::<Vec<_>>());
            assert!(shapes.len() >= 2, "columns {columns}: {shapes:?}");
            assert!(signatures.len() >= 2, "columns {columns}: single pattern");
        }
        assert!(bento_bands(0, 5).is_empty());
    }

    #[test]
    fn expanded_span_follows_image_orientation() {
        let cell = 180.0;
        let gap = 16.0;
        let view_height = 700.0;
        assert_eq!(
            expanded_span_for_aspect(4, view_height, cell, gap, Some(3.0 / 2.0)),
            (4, 3)
        );
        assert_eq!(
            expanded_span_for_aspect(4, view_height, cell, gap, Some(16.0 / 9.0)),
            (4, 2)
        );
        assert_eq!(
            expanded_span_for_aspect(4, view_height, cell, gap, Some(2.0 / 3.0)),
            (2, 3)
        );
        assert_eq!(
            expanded_span_for_aspect(4, view_height, cell, gap, Some(1.0)),
            (3, 3)
        );
        assert_eq!(
            expanded_span_for_aspect(6, view_height, cell, gap, Some(1.5)),
            (4, 3)
        );
        assert_eq!(
            expanded_span_for_aspect(5, 1300.0, cell, gap, Some(3.0 / 2.0)),
            (5, 3)
        );
        assert_eq!(
            expanded_span_for_aspect(5, 1300.0, cell, gap, Some(2.0 / 3.0)),
            (3, 5)
        );
        assert_eq!(
            expanded_span_for_aspect(5, 1300.0, cell, gap, Some(1.0)),
            (5, 5)
        );
        assert_eq!(
            expanded_span_for_aspect(4, view_height, cell, gap, Some(3.0)),
            (4, 2)
        );
        assert_eq!(
            expanded_span_for_aspect(4, view_height, cell, gap, None),
            expanded_span_for_aspect(4, view_height, cell, gap, Some(1.0))
        );
    }

    #[test]
    fn expanded_layout_covers_items_for_wide_and_tall_spans() {
        let cell = 180.0;
        let gap = 16.0;
        let view_height = 700.0;
        for columns in 2..=8usize {
            let normal = bento_bands(40, columns);
            for aspect in [2.0 / 3.0, 3.0 / 2.0, 1.0, 16.0 / 9.0] {
                let (span_cols, span_rows) =
                    expanded_span_for_aspect(columns, view_height, cell, gap, Some(aspect));
                assert!((2..=columns).contains(&span_cols));
                assert!((2..=5).contains(&span_rows));
                for expanded in [0usize, 9, 39] {
                    let bands = bento_bands_expanded(
                        40,
                        columns,
                        Some(ExpandedTile {
                            item_index: expanded,
                            cols: span_cols,
                            rows: span_rows,
                        }),
                    );
                    let mut seen = Vec::new();
                    let mut expanded_info = None;
                    for (band_index, band) in bands.iter().enumerate() {
                        let mut occupied = vec![vec![false; columns]; band.rows];
                        for tile in &band.tiles {
                            assert!(tile.col + tile.cols <= columns);
                            assert!(tile.row + tile.rows <= band.rows);
                            for row in occupied.iter_mut().skip(tile.row).take(tile.rows) {
                                for cell in row.iter_mut().skip(tile.col).take(tile.cols) {
                                    assert!(
                                        !*cell,
                                        "overlap in expanded band {band_index} for {columns} cols {aspect}"
                                    );
                                    *cell = true;
                                }
                            }
                            seen.push(tile.item_index);
                            if tile.item_index == expanded {
                                expanded_info = Some((band_index, tile.clone()));
                            }
                        }
                    }
                    seen.sort_unstable();
                    assert_eq!(seen, (0..40).collect::<Vec<_>>());
                    let (band_index, tile) = expanded_info.unwrap();
                    assert_eq!((tile.cols, tile.rows), (span_cols, span_rows));
                    assert_eq!(bands[band_index].rows, span_rows);
                    let (normal_band, old_tile) = normal
                        .iter()
                        .enumerate()
                        .find_map(|(index, band)| {
                            band.tiles
                                .iter()
                                .find(|tile| tile.item_index == expanded)
                                .map(|tile| (index, tile))
                        })
                        .unwrap();
                    assert_eq!(bands[..normal_band], normal[..normal_band]);
                    let old_center = old_tile.col as f32 + old_tile.cols as f32 / 2.0;
                    assert!(tile.col as f32 <= old_center);
                    assert!(old_center <= (tile.col + tile.cols) as f32);
                }
            }
        }
        assert_eq!(bento_bands_expanded(40, 5, None), bento_bands(40, 5));
        assert_eq!(
            bento_bands_expanded(
                40,
                5,
                Some(ExpandedTile {
                    item_index: 40,
                    cols: 4,
                    rows: 3
                })
            ),
            bento_bands(40, 5)
        );
    }

    #[test]
    fn density_changes_column_count() {
        let dense = grid_columns_for(1200.0, 136.0);
        let large = grid_columns_for(1200.0, 224.0);
        assert!(dense > large);
    }
}
