# License Audit

Date: 2026-12-25. Source: `cargo metadata --format-version 1 --locked` (default features) and `--all-features` (includes optional `semantic` deps). Workspace crates `sift-core` and `sift-cli` are `Apache-2.0`; repository `LICENSE` is Apache-2.0.

## Summary

- default feature graph: 158 packages, 0 missing license fields, 20 distinct license expressions
- all features (includes semantic): 512 packages, 0 missing license fields, 38 distinct license expressions
- no GPL/AGPL/SSPL dependencies found
- weak/copyleft expressions: `option-ext 0.2.0` (MPL-2.0)
- all-features weak/copyleft expressions: `colored 3.1.1` (MPL-2.0), `option-ext 0.2.0` (MPL-2.0), `r-efi 5.3.0` (MIT OR Apache-2.0 OR LGPL-2.1-or-later), `r-efi 7.2.0` (MIT OR Apache-2.0 OR LGPL-2.1-or-later)
- `r-efi` is triple-licensed `MIT OR Apache-2.0 OR LGPL-2.1-or-later`; project uses MIT/Apache option.

## Direct Dependencies

| Crate | Version | License |
|---|---|---|
| anyhow | 1.0.105 | MIT OR Apache-2.0 |
| blake3 | 1.8.9 | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception |
| clap | 4.6.10 | MIT OR Apache-2.0 |
| directories | 6.0.0 | MIT OR Apache-2.0 |
| half | 2.7.1 | MIT OR Apache-2.0 |
| hf-hub | 1.0.0 | Apache-2.0 |
| image | 0.25.10 | MIT OR Apache-2.0 |
| indicatif | 0.17.11 | MIT |
| kamadak-exif | 0.6.2 | BSD-2-Clause |
| libloading | 0.8.9 | ISC |
| open_clip_inference | 0.5.0 | MIT |
| rayon | 1.12.0 | MIT OR Apache-2.0 |
| rusqlite | 0.41.1 | MIT |
| serde | 1.0.230 | MIT OR Apache-2.0 |
| serde_json | 1.0.157 | MIT OR Apache-2.0 |
| sift-cli | 0.2.0 | Apache-2.0 |
| sift-core | 0.2.0 | Apache-2.0 |
| toml | 0.8.23 | MIT OR Apache-2.0 |
| trash | 5.4.2 | MIT |
| usearch | 2.26.6 | Apache-2.0 |
| walkdir | 2.5.1 | Unlicense/MIT |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 |

## License Expression Counts (default feature graph)

| License expression | Packages |
|---|---:|
| MIT OR Apache-2.0 | 98 |
| MIT | 23 |
| Apache-2.0 OR MIT | 7 |
| MIT/Apache-2.0 | 4 |
| Unlicense OR MIT | 3 |
| Apache-2.0 | 2 |
| BSD-2-Clause | 2 |
| BSD-2-Clause OR Apache-2.0 OR MIT | 2 |
| BSD-3-Clause OR Apache-2.0 | 2 |
| MIT OR Apache-2.0 OR Zlib | 2 |
| MIT OR Zlib OR Apache-2.0 | 2 |
| Unlicense/MIT | 2 |
| Zlib | 2 |
| (MIT OR Apache-2.0) AND Unicode-3.0 | 1 |
| 0BSD OR MIT OR Apache-2.0 | 1 |
| CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception | 1 |
| CC0-1.0 OR MIT-0 OR Apache-2.0 | 1 |
| ISC | 1 |
| MPL-2.0 | 1 |
| Zlib OR Apache-2.0 OR MIT | 1 |

## Notes

- `option-ext` MPL-2.0 is transitive via `directories` -> `dirs-sys`; file-level weak copyleft, no source modification, acceptable for desktop CLI and Android use if notices kept.
- semantic feature adds `open_clip_inference` (MIT), `ort`/`ort-sys` (MIT OR Apache-2.0), `usearch` (Apache-2.0), `hf-hub` (Apache-2.0), and `colored` (MPL-2.0, transitive). Android/default builds exclude this graph.
- `ACKNOWLEDGEMENTS.md` lists adapted/reference projects; generated audit uses cargo license metadata, not a legal opinion.
