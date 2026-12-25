#!/usr/bin/env python3
"""Scale benchmark harness: generate synthetic media sets at target counts and
measure wall time, peak child RSS and disk use for sift stages.

Usage:
  scripts/bench_scale.py --sizes 10k,100k --stages scan,dedup --workdir target/bench
  scripts/bench_scale.py --sizes 10k --stages run --binary target/release/sift

Stages: scan, dedup, dates, embed, cluster, classify, organize, run.
Default `dedup` stage runs `dedup plan --kinds exact` (no image decode) on
synthetic placeholder `.jpg` files; use real media for full pipeline runs.
Semantic stages require a CLI built with `--features semantic`.
Outputs a markdown table and JSON.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def parse_count(text: str) -> int:
    t = text.strip().lower()
    mult = 1
    if t.endswith("k"):
        mult, t = 1000, t[:-1]
    elif t.endswith("m"):
        mult, t = 1_000_000, t[:-1]
    return int(float(t) * mult)


def dir_bytes(path: Path) -> tuple[int, int]:
    apparent = 0
    allocated = 0
    for root, _dirs, files in os.walk(path):
        for name in files:
            try:
                st = os.lstat(os.path.join(root, name))
            except OSError:
                continue
            apparent += st.st_size
            allocated += getattr(st, "st_blocks", 0) * 512
    return apparent, allocated


def make_dataset(root: Path, count: int):
    marker = root.parent / f".count-{count}"
    if root.is_dir() and marker.is_file():
        return
    if root.exists():
        shutil.rmtree(root)
    root.mkdir(parents=True)
    dirs = [root / f"d{i:03d}" for i in range(256)]
    for d in dirs:
        d.mkdir()
    # Unique tiny placeholder files; scan hashes bytes, exact-plan groups by hash.
    base = b"sift-bench-"
    for i in range(count):
        d = dirs[i & 255]
        payload = base + str(i).encode()
        with open(d / f"f{i}.jpg", "wb") as f:
            f.write(payload)
    marker.write_text(str(count))


def run_measured(cmd: list[str], env: dict | None = None) -> dict:
    out_f = tempfile.TemporaryFile()
    err_f = tempfile.TemporaryFile()
    try:
        t0 = time.monotonic()
        p = subprocess.Popen(cmd, stdout=out_f, stderr=err_f, env=env)
        pid, status, rusage = os.wait4(p.pid, 0)
        wall = time.monotonic() - t0
        p.returncode = os.waitstatus_to_exitcode(status)
        out_f.seek(0)
        err_f.seek(0)
        err_text = err_f.read().decode("utf-8", "replace")
        maxrss_kb = rusage.ru_maxrss
        if sys.platform == "darwin":
            maxrss_kb = maxrss_kb // 1024
        return {
            "exit": p.returncode,
            "wall_seconds": round(wall, 3),
            "cpu_seconds": round(rusage.ru_utime + rusage.ru_stime, 3),
            "max_rss_mb": round(maxrss_kb / 1024.0, 1),
            "stderr_tail": err_text.strip().splitlines()[-1] if err_text.strip() else "",
        }
    finally:
        out_f.close()
        err_f.close()


def stage_commands(binary: str, out: Path, data: Path, cache: Path, root: Path, stages: list[str], kinds: str, model: str | None):
    base = [binary, "--out", str(out), "--data-dir", str(data), "--cache-dir", str(cache), "--progress", "never", "--json"]

    def ensure_taxonomy():
        tax = data / "taxonomy.toml"
        if not tax.is_file():
            data.mkdir(parents=True, exist_ok=True)
            subprocess.run(
                [binary, "--out", str(out), "--data-dir", str(data), "--cache-dir", str(cache), "--progress", "never", "taxonomy", "init", "--file", str(tax)],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=False,
            )
        return str(tax)

    cmds = {}
    for st in stages:
        if st == "scan":
            cmds[st] = base + ["scan", str(root)]
        elif st == "dedup":
            cmds[st] = base + ["dedup", "plan", "--kinds", kinds]
        elif st == "dates":
            cmds[st] = base + ["dates", "--apply"]
        elif st == "embed":
            cmds[st] = base + ["embed"] + (["--model", model] if model else [])
        elif st == "cluster":
            cmds[st] = base + ["cluster"] + (["--model", model] if model else [])
        elif st == "classify":
            tax = ensure_taxonomy()
            cmds[st] = base + ["classify", "--taxonomy", tax] + (["--model", model] if model else [])
        elif st == "organize":
            tax = ensure_taxonomy()
            cmds[st] = base + ["organize", "--taxonomy", tax, "--apply"] + (["--model", model] if model else [])
        elif st == "run":
            cmds[st] = base + ["run", str(root), "--apply"]
        else:
            raise SystemExit(f"unknown stage: {st}")
    return cmds


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--sizes", default="10k,100k,1m")
    ap.add_argument("--stages", default="scan,dedup")
    ap.add_argument("--workdir", default=str(ROOT / "target" / "bench"))
    ap.add_argument("--binary", default=str(ROOT / "target" / "release" / "sift"))
    ap.add_argument("--kinds", default="exact")
    ap.add_argument("--model", default=None)
    ap.add_argument("--keep", action="store_true", help="keep generated sets and outputs")
    ap.add_argument("--json", default="bench-results.json")
    args = ap.parse_args()

    binary = str(Path(args.binary).resolve())
    if not Path(binary).is_file():
        print(f"error: binary not found: {binary} (build with cargo build --release)", file=sys.stderr)
        return 2
    work = Path(args.workdir).resolve()
    work.mkdir(parents=True, exist_ok=True)
    sizes = [parse_count(s) for s in args.sizes.split(",") if s.strip()]
    stages = [s.strip() for s in args.stages.split(",") if s.strip()]

    results = []
    for n in sizes:
        set_dir = work / f"set-{n}"
        root = set_dir / "root"
        print(f"generating/checking {n} files in {root} ...", file=sys.stderr)
        make_dataset(root, n)
        out = work / f"out-{n}"
        data = work / f"data-{n}"
        cache = work / f"cache-{n}"
        for p in (out, data, cache):
            if p.exists():
                shutil.rmtree(p)
            p.mkdir(parents=True)
        cmds = stage_commands(binary, out, data, cache, root, stages, args.kinds, args.model)
        for st in stages:
            cmd = cmds[st]
            print(f"[{n}] {st}: {' '.join(cmd)}", file=sys.stderr)
            m = run_measured(cmd)
            set_app, set_alloc = dir_bytes(root)
            out_app, out_alloc = dir_bytes(out)
            _, data_alloc = dir_bytes(data)
            out_alloc += data_alloc
            row = {
                "files": n,
                "stage": st,
                "wall_seconds": m["wall_seconds"],
                "cpu_seconds": m["cpu_seconds"],
                "max_rss_mb": m["max_rss_mb"],
                "set_disk_mb_apparent": round(set_app / 1_048_576.0, 1),
                "set_disk_mb_allocated": round(set_alloc / 1_048_576.0, 1),
                "out_disk_mb_allocated": round(out_alloc / 1_048_576.0, 1),
                "exit": m["exit"],
                "note": m["stderr_tail"],
            }
            results.append(row)
            print(
                f"  exit={row['exit']} wall_s={row['wall_seconds']} cpu_s={row['cpu_seconds']} peak_rss={row['max_rss_mb']}MB "
                f"out_disk={row['out_disk_mb_allocated']}MB",
                file=sys.stderr,
            )
            if row["exit"] != 0:
                print(f"  stage failed: {row['note']}", file=sys.stderr)
                break
        if not args.keep:
            shutil.rmtree(set_dir, ignore_errors=True)
            for p in (out, data, cache):
                shutil.rmtree(p, ignore_errors=True)

    print("\n| Files | Stage | Wall s | CPU s | Peak RSS MB | Set disk MB (alloc) | Out disk MB (alloc) | Exit |")
    print("|---:|---|---:|---:|---:|---:|---:|---:|")
    for r in results:
        print(
            f"| {r['files']} | {r['stage']} | {r['wall_seconds']} | {r['cpu_seconds']} | {r['max_rss_mb']} | "
            f"{r['set_disk_mb_allocated']} | {r['out_disk_mb_allocated']} | {r['exit']} |"
        )
    json_path = Path(args.json)
    if not json_path.is_absolute():
        json_path = work / json_path
    json_path.write_text(json.dumps(results, indent=2) + "\n")
    print(f"\nwrote {json_path}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
