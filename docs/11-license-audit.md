# License Audit

Date: 2026-12-25. Source: `cargo metadata --format-version 1 --locked` (default features) and `--all-features` (includes optional `semantic` deps). Workspace crates `sift-core`, `sift-cli`, and `sift-gpui` are `Apache-2.0`; repository `LICENSE` is Apache-2.0. The default graph now includes the Linux GPUI stack via `gpui-kit` (metadata resolves all target platforms).

## Summary

- default feature graph: 825 packages, 0 missing license fields, 39 distinct license expressions
- all features (includes semantic): 954 packages, 0 missing license fields, 44 distinct license expressions
- no required GPL/AGPL/SSPL dependencies found; `self_cell 1.3.0` is dual `Apache-2.0 OR GPL-2.0-only` and project uses Apache-2.0
- weak/copyleft expressions in default graph: `option-ext 0.2.0` (MPL-2.0); `cbindgen 0.28.0/0.29.4` and `dwrote 0.11.5` (MPL-2.0, GPUI transitive/build/platform); `r-efi 5.3.0/7.2.0` (MIT OR Apache-2.0 OR LGPL-2.1-or-later)
- all-features adds `colored 3.1.1` (MPL-2.0) and semantic packages
- `r-efi` is triple-licensed `MIT OR Apache-2.0 OR LGPL-2.1-or-later`; project uses MIT/Apache option.
- `gpui`, `gpui-component`, `gpui-kit`, and `gpui-kit-assets` are Apache-2.0.

## Direct Dependencies

| Crate | Version | License |
|---|---|---|
| anyhow | 1.0.105 | MIT OR Apache-2.0 |
| blake3 | 1.8.9 | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception |
| clap | 4.6.10 | MIT OR Apache-2.0 |
| directories | 6.0.0 | MIT OR Apache-2.0 |
| gpui-kit | 1.1.0 | Apache-2.0 |
| half | 2.7.1 | MIT OR Apache-2.0 |
| hf-hub | 1.0.0 | Apache-2.0 |
| image | 0.25.10 | MIT OR Apache-2.0 |
| indicatif | 0.17.11 | MIT |
| kamadak-exif | 0.6.2 | BSD-2-Clause |
| libc | 0.2.192 | MIT OR Apache-2.0 |
| libloading | 0.8.9 | ISC |
| open_clip_inference | 0.5.0 | MIT |
| rayon | 1.12.0 | MIT OR Apache-2.0 |
| rusqlite | 0.41.1 | MIT |
| serde | 1.0.230 | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | MIT OR Apache-2.0 |
| sift-cli | 0.2.0 | Apache-2.0 |
| sift-core | 0.2.0 | Apache-2.0 |
| sift-gpui | 0.2.0 | Apache-2.0 |
| toml | 0.8.23 | MIT OR Apache-2.0 |
| trash | 5.4.2 | MIT |
| usearch | 2.26.6 | Apache-2.0 |
| walkdir | 2.5.1 | Unlicense/MIT |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 |

## License Expression Counts (default feature graph)

| License expression | Packages |
|---|---:|
| MIT OR Apache-2.0 | 365 |
| MIT | 179 |
| Apache-2.0 OR MIT | 64 |
| Apache-2.0 | 47 |
| MIT/Apache-2.0 | 33 |
| Unicode-3.0 | 22 |
| Zlib OR Apache-2.0 OR MIT | 20 |
| Unlicense OR MIT | 18 |
| BSD-3-Clause | 8 |
| MIT OR Apache-2.0 OR Zlib | 7 |
| BSD-2-Clause | 6 |
| Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | 5 |
| ISC | 5 |
| Apache-2.0/MIT | 4 |
| MPL-2.0 | 4 |
| Apache-2.0 OR ISC OR MIT | 3 |
| Zlib | 3 |
| 0BSD | 2 |
| Apache-2.0 OR MIT OR Zlib | 2 |
| BSD-2-Clause OR Apache-2.0 OR MIT | 2 |
| BSD-2-Clause OR MIT OR Apache-2.0 | 2 |
| BSD-3-Clause OR Apache-2.0 | 2 |
| CC0-1.0 OR MIT-0 OR Apache-2.0 | 2 |
| MIT / Apache-2.0 | 2 |
| MIT OR Apache-2.0 OR LGPL-2.1-or-later | 2 |
| MIT OR Zlib OR Apache-2.0 | 2 |
| Unlicense/MIT | 2 |
| (Apache-2.0 OR MIT) AND BSD-3-Clause | 1 |
| (MIT OR Apache-2.0) AND NCSA | 1 |
| (MIT OR Apache-2.0) AND Unicode-3.0 | 1 |
| 0BSD OR MIT OR Apache-2.0 | 1 |
| Apache-2.0 / MIT | 1 |
| Apache-2.0 AND ISC | 1 |
| Apache-2.0 OR BSL-1.0 | 1 |
| Apache-2.0 OR GPL-2.0-only | 1 |
| BSL-1.0 | 1 |
| CC0-1.0 | 1 |
| CC0-1.0 OR Apache-2.0 | 1 |
| CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | 1 |

## Notes

- `option-ext` MPL-2.0 is transitive via `directories` -> `dirs-sys`; file-level weak copyleft, no source modification, acceptable for desktop CLI and Android use if notices kept.
- GPUI graph adds MPL-2.0 build/platform transitive crates (`cbindgen`, `dwrote`); all are file-level weak copyleft, no source modification; keep notices if shipping binaries.
- semantic feature adds `open_clip_inference` (MIT), `ort`/`ort-sys` (MIT OR Apache-2.0), `usearch` (Apache-2.0), `hf-hub` (Apache-2.0), and `colored` (MPL-2.0, transitive). Android/default builds exclude this semantic graph.
- `ACKNOWLEDGEMENTS.md` lists adapted/reference projects; generated audit uses cargo license metadata, not a legal opinion.
