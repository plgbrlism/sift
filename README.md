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
cargo run -p sift-gpui --
```

Optional AI tagging build:

```sh
cargo run -p sift-gpui --features semantic --
```

The app opens one window with a fixed comfortable Material 3 expressive layout. The top floating pill bar is always visible. There is no sidebar, app logo, density control, or separate scan button.

- **Photos:** asymmetric bento grid for photos and videos. Empty state says `Choose pictures folder`. Choosing a folder scans automatically and asks for an output folder. The grid keeps in-grid expansion and a floating details card.
- **Duplicates:** finds duplicates automatically using Same file, Edited, Resized, Similar, and Video match types. Review is a carousel: recommended **Keep**, candidate **Duplicate**, actions **Keep both** and **Remove copy**. Per-copy decisions save immediately. **Remove N copies** asks for confirmation and sends only approved copies to OS trash.
- **Dates:** Year, Month, and Week chips update the dry-run preview automatically. **Sort files** asks for confirmation.
- **Tags:** optional semantic build. Define tags with name and prompt words, remove tags, download the MobileCLIP2 model explicitly, then **Tag photos** indexes and classifies in one action. Optional **Copy tagged** copies into the chosen output folder.
- **History:** grouped operation cards, not one row per file. Each card shows action, file count, failures, time, and **Undo** when reversible. Undo applies to that operation only.

Hamburger menu: Settings, Audit, Doctor, Close, and **About sift** last. Settings changes theme, dynamic color seed, and folders. Dynamic color generates Material 3 light and dark tonal roles from the selected seed. Apply confirmations show the destination and let you change it.

Keys:

- `Ctrl+Shift+S`: open Settings.
- `Esc`: close an overlay or collapse the expanded photo.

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
