# Release and Versioning

sift uses one version for the workspace, both crates, and the Android app. Git
tags and GitHub releases use `vX.Y.Z`. The tag, `Cargo.toml`, and Android
`versionName` must match.

## Packages

| Package | Path | Contents |
|---|---|---|
| `sift-media-core` | `crates/sift-media-core` | Library crate |
| `sift-media` | `crates/sift-media` | CLI package with binary `sift` |
| `sift-mobile-ffi` | `crates/sift-mobile-ffi` | JNI library `libsift_mobile_ffi.so` |
| Android app | `android/` | Compose app, application ID `app.sift.android` |

Before 1.0, use a minor bump for breaking or behavior changes. Use a patch bump
for fixes. Do not reuse a published version.

## Release assets

A 1.0 GitHub release contains exactly:

```text
sift-1.0.0-x86_64-unknown-linux-gnu.tar.gz
sift-1.0.0-aarch64-unknown-linux-gnu.tar.gz
sift-1.0.0-aarch64-apple-darwin.tar.gz
sift-1.0.0-x86_64-pc-windows-msvc.zip
sift-android-1.0.0-arm64.apk
SHA256SUMS
SHA256SUMS.sigstore.json
```

No model files are allowed in any asset. Every CLI archive contains `LICENSE`,
`ACKNOWLEDGEMENTS.md`, and `licenses/`. The APK contains the same notice texts
under `assets/licenses/` and has no `INTERNET` permission.

## Prepare

1. Update `CHANGELOG.md` with a `## [X.Y.Z] - YYYY-MM-DD` section. Include
   `### Compatibility` and `### Release gates` with every gate ID and its
   truthful status. Follow `docs/release-checklist.md`.
2. Merge the change on `main`.
3. Confirm CI passes.
4. Run `scripts/release.sh X.Y.Z --dry-run`.

The changelog section becomes the GitHub release notes.

## Publish

Run `scripts/release.sh X.Y.Z`, or use `patch`, `minor`, or `major` to compute
the next version.

The script performs these steps:

1. Check branch, clean tree, remote, `gh` auth, Cargo ownership, tag absence,
   changelog section, and release-gate notes for a 1.0 release.
2. Bump the workspace version and the internal crate dependency. Update
   Android `versionName` with the release tooling when the Android module is
   present.
3. Regenerate CLI docs and update the current-version example in
   `docs/07-cli-and-config.md`.
4. Run formatting, Clippy, tests, release build, and generated-doc checks.
5. Commit the bump and run `cargo publish --workspace --dry-run --locked`.
6. Tag `vX.Y.Z` and push `main` plus the tag.
7. Wait for CI and the release workflow.
8. Verify the draft release contains the four CLI archives, the Android APK,
   `SHA256SUMS`, and the Sigstore bundle.
9. Publish `sift-media-core`, wait for registry visibility, then publish
   `sift-media`.
10. Publish the GitHub release with the changelog notes through `gh`.

The release workflow creates a draft only. It does not publish crates or
publish the GitHub release.

## Release workflow

`.github/workflows/release.yml` runs on `v*` tags and manual dispatch.

- Validate checks tag/version matches, requires `android/` and
  `crates/sift-mobile-ffi/`, and runs the artifact-verifier self-test.
- The package matrix builds the four CLI archives. It uploads exact archive
  files, not per-archive `.sha256` sidecars.
- The Android job pins Rust 1.89.0, JDK 17, Android SDK platform 37.1,
  build-tools 36.0.0, NDK 28.2.13676358, and cargo-ndk 4.1.2. It builds the
  arm64 FFI library, strips it, builds the release APK, and signs it with
  `apksigner` using the repository release key. The Android build must set
  `ndk.abiFilters` to `arm64-v8a` because `androidx.graphics.path` otherwise
  packages other ABIs.
- `scripts/verify-release-artifacts.sh` checks signatures, package ID,
  version code, arm64-only ABIs, absent `INTERNET` permission, absent model
  files, required notices, and archive contents. The release job fails before
  upload if any check fails.
- The release job creates `SHA256SUMS` over the five archives only and signs it
  keylessly with Sigstore cosign. It creates a draft release.

## Signing

GitHub release secrets:

- `ANDROID_RELEASE_KEYSTORE_BASE64` — base64 of the PKCS12/JKS release keystore
- `ANDROID_RELEASE_KEYSTORE_PASSWORD`
- `ANDROID_RELEASE_KEY_ALIAS`
- `ANDROID_RELEASE_KEY_PASSWORD`

Keep the keystore and passwords outside git. The workflow decodes the keystore
to the runner temp directory, signs the APK, and deletes the runner directory
after the job. Never add a keystore, `keystore.properties`, or password to the
repository.

Release builds are signed by the repository release key. Debug builds use the
debug key and cannot update a release build. F-Droid signs its own APK.
Uninstall before switching between GitHub and F-Droid builds. Library state
remains in `Sift/.sift/`; app cache and imported model files do not survive
uninstall.

### Key rotation

Keep an offline backup of the release key and passwords. Rotate only after
compromise or key loss. A new key cannot update an installed app with the same
application ID. Publish a rotation notice, bump to a new major version, and
tell users to uninstall before installing the new-key APK. Shared library state
survives; app cache and imported model files do not. Keep the old key only for
any final old-key build and then retire it.

### Version code

`versionCode` is deterministic and checked in by formula:

```text
versionCode = major * 1_000_000 + minor * 1_000 + patch
```

Minor and patch must be below 1000. Do not use wall-clock time. The release
verifier recomputes this value from the tag version and rejects a mismatch.

## Release gates

Gate status comes from `research/unified-android/15-open-questions.md` and dated
evidence records. `docs/device-matrix.md` records device results.
`docs/release-checklist.md` is the per-release checklist.

A 1.0 GitHub release requires `G-NDK`, `G-FFI`, `G-STORAGE`, `G-ONNX`,
`G-USEARCH`, `G-VIDEO`, `G-LICENSE`, `G-MEMORY`, and `G-DEVICE` to be `Passed`
with a date. `G-DECODE` may be unpassed only when unsupported inputs are
reported. `G-FDROID` may be unpassed for a GitHub-only release. State every
unpassed gate in the release notes.

`scripts/release.sh` refuses a 1.0 publish when the changelog section omits a
gate or when a required gate is not marked passed with a date.

## F-Droid

F-Droid is a target, not a 1.0 prerequisite for GitHub releases. The current
gate is blocked; see
`research/unified-android/references/g-fdroid-report.md`. Do not add a recipe
or listing until a no-network recipe test passes. GitHub releases can ship
first.

## Failure handling

- Failed local checks roll back the bump before any commit or push.
- Failed CI or release workflow leaves the tag and draft unpublished. Fix the
  issue before publishing crates.
- A published crate cannot be withdrawn. If one crate succeeds and the next
  fails, fix the cause and rerun the publish step. Do not delete the tag after
  a crate is published.
- Missing signing secrets or a missing APK fails the tag workflow. Do not
  attach an unsigned APK.

## Verification

```sh
bash scripts/verify-release-artifacts.sh --self-test
gh run list --limit 5
gh release view vX.Y.Z
cargo info sift-media@X.Y.Z
cargo info sift-media-core@X.Y.Z
```
