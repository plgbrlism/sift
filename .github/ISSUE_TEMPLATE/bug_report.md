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
sift --out <your-out> doctor --json
```

Attach `<your-out>/doctor/report.json` and `summary.txt` (contains version,
OS, tool availability, model state, roots online/offline, catalog counts and
manifest list). If a command failed, also attach the tail of
`<your-out>/manifests/journal.jsonl` if relevant.

## Command
```bash
# paste the full sift command(s)
```

## Environment
- OS / arch:
- `sift --version`:
- `ffmpeg -version` (first line):
- Model id and license notice from `sift models fetch` / `doctor`:
- Output filesystem (local / network / external):

## Safety
- [ ] This is not a security issue (report security privately if it is).
- [ ] I kept copies of any files that were moved or changed.
