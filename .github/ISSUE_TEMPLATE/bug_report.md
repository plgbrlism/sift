---
name: Bug report
about: Report a crash, wrong result, data-safety issue, or platform problem
title: ""
labels: bug
---

## What happened
Describe the command and result. Include exact error text.

## Support bundle
Run and attach the support bundle (no media is copied, only diagnostics):

```bash
sift --data-dir <your-data> doctor --json
```

Attach `<data-dir>/doctor/report.json` and `summary.txt` (contains version,
OS, tool availability, model state, roots online/offline, catalog counts and
manifest list). The bundle is path-redacted by default: absolute paths use
`<out>`, `<data>`, `<catalog>`, `<model-dir>`, `<root-N>`; journal-tail
`src`/`dst`/`meta` entries are `<redacted>`. No media bytes, credentials,
environment values, or taxonomy examples are copied. Review the bundle before
attaching.

## Command
```bash
# paste the full sift command(s)
```

## Environment
- OS / arch:
- `sift --version`:
- `ffmpeg -version` (first line):
- Model id from `sift doctor` / `sift models fetch`:
- Output filesystem (local / network / external):

## Safety
- [ ] This is not a security issue (report security privately if it is).
- [ ] I kept copies of any files that were moved or changed.
