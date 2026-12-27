# Release and Versioning

sift uses one version for the workspace and both crates. Git tags and GitHub releases use `vX.Y.Z`.

## Packages

| Package | Path | Contents |
|---|---|---|
| `sift-media-core` | `crates/sift-media-core` | Library crate |
| `sift-media` | `crates/sift-media` | CLI package with binary `sift` |

Before 1.0, use a minor bump for breaking or behavior changes. Use a patch bump for fixes. Do not reuse a published version.

## Prepare

1. Update `CHANGELOG.md` with a `## [X.Y.Z] - YYYY-MM-DD` section.
2. Merge the change on `main`.
3. Confirm CI passes.
4. Run `scripts/release.sh X.Y.Z --dry-run`.

The changelog section becomes the GitHub release notes.

## Publish

Run `scripts/release.sh X.Y.Z`, or use `patch`, `minor`, or `major` to compute the next version.

The script performs these steps:

1. Check branch, clean tree, remote, `gh` auth, Cargo ownership, tag absence, and changelog section.
2. Bump the workspace version, the internal crate dependency, and `Cargo.lock`.
3. Regenerate CLI docs and update the current-version example in `docs/07-cli-and-config.md`.
4. Run formatting, Clippy, tests, release build, and generated-doc checks.
5. Commit the bump and run `cargo publish --workspace --dry-run --locked`.
6. Tag `vX.Y.Z` and push `main` plus the tag.
7. Wait for CI and the release workflow.
8. Verify the draft release contains four platform archives, `SHA256SUMS`, and the Sigstore bundle.
9. Publish `sift-media-core`, wait for registry visibility, then publish `sift-media`.
10. Publish the GitHub release with the changelog notes through `gh`.

The release workflow creates a draft only. It does not publish crates or publish the GitHub release.

## Failure handling

- Failed local checks roll back the bump before any commit or push.
- Failed CI or release workflow leaves the tag and draft unpublished. Fix the issue before publishing crates.
- A published crate cannot be withdrawn. If one crate succeeds and the next fails, fix the cause and rerun the publish step. Do not delete the tag after a crate is published.

## Verification

```sh
gh run list --limit 5
gh release view vX.Y.Z
cargo info sift-media@X.Y.Z
cargo info sift-media-core@X.Y.Z
```
