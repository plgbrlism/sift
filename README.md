# sift

sift sorts photos and videos on your computer. It finds duplicate copies and moves files into folders by capture date. sift works offline. It does not send files to a server.

sift uses a dry-run first. It changes files only when you confirm an action. Every move is recorded. You can undo a move later.

## Requirements

- Rust 1.101 or newer for the desktop app.
- `ffmpeg` and `ffprobe` for video support.
- `libheif` for HEIC, HEIF, and AVIF files. This is optional.
- Linux with Wayland for the desktop app. macOS and Windows need more work.

The desktop app uses Product Sans when the font is installed. If Product Sans is missing, it uses Roboto, then the system font.

## Build

```sh
cargo build --release
cargo run -p sift-cli -- --help
cargo run -p sift-gpui -- /path/to/photos
```

The command-line binary is `target/release/sift`. The desktop binary is `target/release/sift-gpui`.

## Command line

Use `--out` for the media output folder. Use `--data-dir` for the catalog, journal, and reports. Use `--cache-dir` for frames, indexes, and models.

Run the default workflow. It scans, plans duplicate cleanup, and plans a month date sort. It does not move files without `--apply`.

```sh
sift --out ~/Pictures/sorted run ~/Pictures/archive
sift --out ~/Pictures/sorted run ~/Pictures/archive --apply
```

Run one step at a time:

```sh
sift scan ~/Pictures/archive
sift dedup plan
sift dedup apply
sift dates --apply
sift undo
```

Use `sift audit` to write a report. Use `sift doctor` to write a support bundle. Use `sift status` to show counts and the active job.

Every command accepts `--json`. Add `--progress never` to hide progress output.

## Desktop app

```sh
cargo run -p sift-gpui -- /path/to/photos
```

The app has five screens:

- **Library:** asymmetric bento photo grid with mixed tile sizes, search, filters, tile size, and a details panel.
- **Overview:** show file counts, duplicate plan, date plan, and folders.
- **Plan:** make a date plan, a duplicate plan, or a review page. Apply actions ask for confirmation.
- **History:** show file actions. Undo asks for confirmation.
- **Settings:** choose theme, tile size, date group, and folders.

The app remembers the theme, sidebar open state, tile size, details panel, and last screen. Thumbnails load in the background and stay in the cache folder.

Use the sidebar button or `Ctrl+B` to show or hide the sidebar. The open sidebar shows icons and labels. The closed sidebar shows icons only. Use the theme button in the header to switch between light and dark theme.

Select a photo to expand its tile inside the grid. The expanded shape follows the photo: landscape photos grow wide, portrait photos grow tall, and square photos stay near square. The app chooses the largest fitting tile and keeps the photo near the clicked position. The tile grows with a short animation. Neighbors fill the space around it and move into place. The grid scrolls to keep the photo visible. Select another photo to move the expansion. Select the expanded tile again or press `Esc` to collapse it.

The details panel shows the path, format, dimensions, orientation, size, and modified time.

Keys:

- `Ctrl+B`: show or hide the sidebar.
- `Ctrl+F`: focus search.
- `Ctrl+I`: show or hide the details panel.
- `Ctrl+R`: rescan the folder.
- `Ctrl+-`, `Ctrl+=`, `Ctrl+0`: change tile size.
- `Ctrl+Shift+S`: open Settings.
- `Esc`: collapse the expanded photo, close a dialog, or clear the selection.

The desktop app holds the data folder lock while it is open. A command-line command cannot write to the same data folder at the same time.

## Safety

- sift does not overwrite a file.
- sift checks file content before it moves or restores a file.
- sift writes a journal before it changes files.
- Apply actions need confirmation in the desktop app.
- Use `sift undo` or the History screen to restore a move.
- Keep a backup of important files.

## Status

See [docs/roadmap.md](docs/roadmap.md) for current status and next steps.
