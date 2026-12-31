# Release Checklist

Use this checklist for every public GitHub release. The release workflow creates
a draft only. Publishing requires manual checks from this file and
`scripts/release.sh`.

## Release notes block

Add this structure to the `CHANGELOG.md` section for the release. Every gate ID
must be present. Use the real date and evidence link when a gate passes.

```markdown
### Compatibility

- Library state is stored in `Sift/.sift/` below each library root.
- Old 0.3.1 multi-root catalog and state are not imported or migrated. There is no legacy bridge or workspace migration. Existing media is not touched.
- Old `--state-dir`, `--out`, and multi-root commands are not accepted.
- Legacy `dates.plan.json` files remain read-only and are not applied by 1.0.
- Photo Sorter 1.0.0 run records are not imported. Existing media is scanned normally.
- No model weights are included in any release asset. Android 1.0 has no `INTERNET` permission and no model downloader.
- F-Droid uses a different signing key. F-Droid status: <GitHub-only or listed>.

### Release gates

- G-NDK: <Passed|Unpassed|Blocked> <YYYY-MM-DD> — <evidence>
- G-FFI: <Passed|Unpassed|Blocked> <YYYY-MM-DD> — <evidence>
- G-STORAGE: <Passed|Unpassed|Blocked> <YYYY-MM-DD> — <evidence>
- G-ONNX: <Passed|Unpassed|Blocked> <YYYY-MM-DD> — <evidence>
- G-USEARCH: <Passed|Unpassed|Blocked> <YYYY-MM-DD> — <evidence>
- G-DECODE: <Passed|Unpassed|Blocked> <YYYY-MM-DD> — <evidence>
- G-VIDEO: <Passed|Unpassed|Blocked> <YYYY-MM-DD> — <evidence>
- G-FDROID: <Passed|Unpassed|Blocked> <YYYY-MM-DD> — <evidence>
- G-LICENSE: <Passed|Unpassed|Blocked> <YYYY-MM-DD> — <evidence>
- G-MEMORY: <Passed|Unpassed|Blocked> <YYYY-MM-DD> — <evidence>
- G-DEVICE: <Passed|Unpassed|Blocked> <YYYY-MM-DD> — <evidence>
```

A 1.0 release requires these gates marked `Passed YYYY-MM-DD`:
`G-NDK`, `G-FFI`, `G-STORAGE`, `G-ONNX`, `G-USEARCH`, `G-VIDEO`, `G-LICENSE`,
`G-MEMORY`, `G-DEVICE`.

`G-DECODE` may be unpassed only when unsupported HEIC or AVIF input is reported
to the user. `G-FDROID` may be unpassed for a GitHub-only release.

## Pre-tag checks

- [ ] `G-DEVICE` matrix passes for physical Android 11 API 30 arm64 and
      physical current Android arm64 on primary shared storage.
- [ ] `docs/device-matrix.md` links dated evidence for every required row.
- [ ] `G-LICENSE` has a written determination or release semantics are disabled
      by an owner decision. `G-LICENSE` is not unpassed for a semantic 1.0
      release.
- [ ] `G-FDROID` is marked blocked or unsupported unless a dated pass exists.
      No F-Droid recipe is added while the gate is blocked.
- [ ] All other unpassed gates are named in the release notes.
- [ ] No model weights are present in git, APK, CLI archives, or release assets.
- [ ] Android manifest has no `INTERNET` permission and no model downloader.
- [ ] Notices are current for sift, Photo Sorter, Lucide, GeoNames, MobileCLIP2,
      and ONNX Runtime.
- [ ] Release keystore secrets are configured in GitHub.
- [ ] `CHANGELOG.md` has the compatibility and release-gate sections.
- [ ] `scripts/release.sh X.Y.Z --dry-run` passes.

## Draft verification

- [ ] Draft assets match the expected four CLI archives, Android APK,
      `SHA256SUMS`, and `SHA256SUMS.sigstore.json`.
- [ ] `SHA256SUMS` covers exactly the five archives, including the APK.
- [ ] The APK is signed by the repository release key.
- [ ] The APK package is `app.sift.android`, version name matches the tag, and
      version code matches `major * 1_000_000 + minor * 1_000 + patch`.
- [ ] The APK contains only `arm64-v8a` native libraries and the JNI library.
- [ ] The APK contains no model files and no `INTERNET` permission.
- [ ] Every CLI archive contains `LICENSE`, `ACKNOWLEDGEMENTS.md`, `licenses/`,
      and the platform binary.
- [ ] Release notes list every gate and compatibility warning.
- [ ] Draft is not published while a required gate is unpassed.

## Publish

Run `scripts/release.sh X.Y.Z` only after the checklist passes. For a 1.0
release, the script refuses to publish if a required gate is not marked
`Passed` with a date.
