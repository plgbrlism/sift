# Roadmap

Status: 2026-12-25.

## Done

- Command-line sorter for photos and videos.
- Exact and near-duplicate detection. Video check.
- Date sort by year, month, or week.
- Dry-run first. Apply needs confirmation.
- Hash check before move and restore.
- No-overwrite moves. Safe rename, hardlink, and copy paths.
- Journal, crash recovery, and undo.
- Data folder lock for one writer at a time.
- Core service layer that the command line and desktop app share.
- Progress events, cancel token, typed errors, and action history.
- Bento-style photo grid with background thumbnail cache.
- Search, filters, tile size, details panel, and resizable sidebar.
- Light, dark, and system themes. Saved UI settings.
- Keyboard shortcuts and focus states.
- Linux, macOS, and Windows CI for the default build.

## Next

1. Test the desktop app on a real photo folder with a pilot user.
2. Fix issues from the pilot.
3. Build the Android app. Use MediaStore for media and dates.
4. Add release packages for Linux and Windows.
5. Add a 1M file benchmark.
6. Add desktop app support for macOS and Windows.

## Open checks

- Test moves on a real exFAT or FAT32 drive.
- Check the desktop app with a manual screen review.
- Test a full release package install.
- Add more real-photo accuracy checks.

## Rules

- Keep dry-run as the default.
- Ask before an apply action.
- Do not overwrite a file.
- Check content before a move or restore.
- Record every file action in the journal.
- Keep the command line as a fallback.
- Do not use a server or cloud service.
