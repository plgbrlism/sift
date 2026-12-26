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

The app opens one window. It shows no folder picker path by default and does not scan the current directory. The empty Library says `Choose pictures folder`. After you choose a pictures folder, the app asks for an output folder. Apply sheets show the output folder and let you change it.

The top bar has a floating pill tab bar, a menu button, and window controls. There is no sidebar.

- **Library:** asymmetric bento grid for photos and videos, search, filters, tile size, and in-grid expansion. Details open as a small floating card.
- **Sort:** date sorting by Year, Month, or Week. `Preview` is dry-run; `Apply` asks for confirmation.
- **Dedup:** choose Exact, Creation, Resized, Similar, or Video matches. `Preview` plans, `Stage` moves copies to reversible staging, `Clean` moves copies to OS trash, and `Review` writes the local review page.
- **AI:** optional build with `cargo run -p sift-gpui --features semantic --`. Download the model, index media, cluster media, label media, and sort by labels into the chosen output folder.
- **History:** file actions and `Undo`. Undo asks for confirmation.

The menu has Settings, Audit, and Doctor. Settings changes the theme, dynamic color seed, tile size, and folders. Dynamic color generates the Material 3 light and dark tonal roles from the selected seed color.

Photo expansion uses a short ease-out layout transition with no spring or overshoot. Thumbnails and video frames load in the background and stay in the cache folder.

Keys:

- `Ctrl+F`: focus search.
- `Ctrl+R`: rescan the folder.
- `Ctrl+-`, `Ctrl+=`, `Ctrl+0`: change tile size.
- `Ctrl+Shift+S`: open Settings.
- `Esc`: collapse the expanded photo or close an overlay.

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
