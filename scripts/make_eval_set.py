#!/usr/bin/env python3
"""Generate a deterministic labeled dedup evaluation set.

Requires Pillow and ffmpeg (with libx264). Produces media plus labels.json:

  python3 scripts/make_eval_set.py --out /tmp/sift-eval
  sift --out /tmp/sift-eval-out eval --set /tmp/sift-eval

Kinds covered: exact copies, Google Takeout creation edits, resized images,
recompressed/screenshot-style similar images, hard-negative bursts, video
re-encodes. The set is synthetic and reproducible; use real labeled photos for
final tuning before a release.
"""
import argparse
import json
import random
import shutil
import subprocess
import sys
from pathlib import Path

try:
    from PIL import Image, ImageDraw, ImageEnhance, ImageFilter, ImageOps
except ImportError:
    print("error: Pillow is required (pip install pillow or use uv)", file=sys.stderr)
    sys.exit(1)

W, H = 1200, 800


def make_scene(seed: int, w: int = W, h: int = H) -> Image.Image:
    rnd = random.Random(seed)
    c1 = (rnd.randint(10, 120), rnd.randint(20, 140), rnd.randint(40, 160))
    c2 = (rnd.randint(140, 250), rnd.randint(120, 240), rnd.randint(100, 240))
    grad = ImageOps.colorize(Image.linear_gradient("L"), black=c1, white=c2)
    img = grad.resize((w, h)).convert("RGB")
    # low-frequency texture survives resizing
    noise = Image.effect_noise((max(8, w // 12), max(8, h // 12)), 30).resize(
        (w, h), Image.Resampling.BICUBIC
    )
    img = Image.blend(img, ImageOps.colorize(noise, black=(40, 40, 40), white=(220, 220, 220)), 0.18)
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    for _ in range(rnd.randint(5, 9)):
        shape = rnd.choice(["ellipse", "rect", "poly", "line", "arc"])
        color = (
            rnd.randint(0, 255),
            rnd.randint(0, 255),
            rnd.randint(0, 255),
            rnd.randint(90, 220),
        )
        x0, y0 = rnd.randint(-w // 6, w), rnd.randint(-h // 6, h)
        x1, y1 = x0 + rnd.randint(w // 12, w // 2), y0 + rnd.randint(h // 12, h // 2)
        if shape == "ellipse":
            d.ellipse([x0, y0, x1, y1], fill=color)
        elif shape == "rect":
            d.rectangle([x0, y0, x1, y1], fill=color)
        elif shape == "poly":
            pts = [(x0 + rnd.randint(-80, 80), y0 + rnd.randint(-80, 80)) for _ in range(5)]
            d.polygon(pts, fill=color)
        elif shape == "line":
            d.line([x0, y0, x1, y1], fill=color[:3] + (255,), width=rnd.randint(3, 18))
        else:
            d.arc([x0, y0, x1, y1], rnd.randint(0, 180), rnd.randint(190, 360), fill=color[:3] + (255,), width=rnd.randint(4, 16))
    img = Image.alpha_composite(img.convert("RGBA"), layer).convert("RGB")
    img = img.filter(ImageFilter.GaussianBlur(radius=rnd.uniform(0.6, 1.6)))
    # unique-ish label block per scene
    d = ImageDraw.Draw(img)
    tag = f"scene-{seed}"
    d.rectangle([20, h - 48, 210, h - 16], fill=(20, 20, 20))
    d.text((30, h - 42), tag, fill=(235, 235, 235))
    return img


def save_jpg(img: Image.Image, path: Path, quality: int = 90):
    path.parent.mkdir(parents=True, exist_ok=True)
    img.save(path, "JPEG", quality=quality, optimize=True)


def make_video_pair(outdir: Path, idx: int, hue: int):
    outdir.mkdir(parents=True, exist_ok=True)
    orig = outdir / f"v{idx}.mp4"
    reenc = outdir / f"v{idx}_reencoded.mp4"
    filt = f"hue=h={hue}" if hue else "null"
    subprocess.run(
        [
            "ffmpeg", "-v", "error", "-y",
            "-f", "lavfi", "-i", f"testsrc2=size=640x360:rate=25:duration=2",
            "-vf", filt,
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", str(orig),
        ],
        check=True,
    )
    subprocess.run(
        [
            "ffmpeg", "-v", "error", "-y", "-i", str(orig),
            "-vf", "scale=480:270",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "33", str(reenc),
        ],
        check=True,
    )
    return [f"video/{orig.name}", f"video/{reenc.name}"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--scenes", type=int, default=10)
    ap.add_argument("--negatives", type=int, default=8)
    ap.add_argument("--force", action="store_true")
    args = ap.parse_args()
    out = Path(args.out)
    if out.exists() and any(out.iterdir()):
        if not args.force:
            print(f"error: {out} exists and is not empty; pass --force to replace", file=sys.stderr)
            return 2
        shutil.rmtree(out)
    out.mkdir(parents=True, exist_ok=True)
    items = []

    for i in range(args.scenes):
        # exact copy
        img = make_scene(1000 + i)
        save_jpg(img, out / "exact" / f"e{i:02}.jpg", 88)
        shutil.copyfile(out / "exact" / f"e{i:02}.jpg", out / "exact" / f"e{i:02}_copy.jpg")
        items.append({"id": f"exact-{i:02}", "kind": "exact", "files": [f"exact/e{i:02}.jpg", f"exact/e{i:02}_copy.jpg"]})

        # Takeout creation edit
        img = make_scene(2000 + i)
        save_jpg(img, out / "takeout" / f"t{i:02}.jpg", 88)
        edited = ImageEnhance.Brightness(img).enhance(1.14)
        ed = ImageDraw.Draw(edited)
        ed.rectangle([W - 180, 20, W - 20, 70], fill=(240, 200, 40))
        ed.text((W - 165, 32), "edited", fill=(30, 30, 30))
        save_jpg(edited, out / "takeout" / f"t{i:02}-edited.jpg", 86)
        items.append({"id": f"creation-{i:02}", "kind": "creation", "files": [f"takeout/t{i:02}.jpg", f"takeout/t{i:02}-edited.jpg"]})

        # resized images
        img = make_scene(3000 + i)
        save_jpg(img, out / "resized" / f"r{i:02}.jpg", 95)
        small = img.resize((W // 2, H // 2), Image.Resampling.LANCZOS)
        save_jpg(small, out / "resized" / f"r{i:02}_half.jpg", 92)
        items.append({"id": f"resized-{i:02}", "kind": "resized", "files": [f"resized/r{i:02}.jpg", f"resized/r{i:02}_half.jpg"]})

        # similar (review-only): recompressed and screenshot-chrome variants
        img = make_scene(4000 + i)
        save_jpg(img, out / "similar" / f"s{i:02}.jpg", 95)
        save_jpg(img, out / "similar" / f"s{i:02}_q30.jpg", 30)
        shot = img.copy()
        sd = ImageDraw.Draw(shot)
        sd.rectangle([0, 0, W, 36], fill=(245, 245, 245))
        sd.text((16, 10), f"viewer - s{i:02}.jpg", fill=(30, 30, 30))
        shot.save(out / "similar" / f"s{i:02}_screenshot.png")
        items.append({"id": f"similar-{i:02}", "kind": "similar", "files": [f"similar/s{i:02}.jpg", f"similar/s{i:02}_q30.jpg", f"similar/s{i:02}_screenshot.png"]})

    for i in range(args.negatives):
        img = make_scene(5000 + i)
        save_jpg(img, out / "negatives" / f"n{i:02}_a.jpg", 90)
        # burst-like frame: same scene, small overlay and brightness shift
        burst = ImageEnhance.Brightness(img).enhance(1.04)
        bd = ImageDraw.Draw(burst)
        bd.ellipse([260 + i * 13, 240, 430 + i * 13, 410], fill=(30, 120, 190))
        if i % 2 == 1:
            # different resolution burst frame: must not trigger resized
            burst = burst.resize((W * 3 // 4, H * 3 // 4), Image.Resampling.LANCZOS)
        save_jpg(burst, out / "negatives" / f"n{i:02}_b.jpg", 88)
        items.append({"id": f"neg-{i:02}-a", "kind": "singleton", "files": [f"negatives/n{i:02}_a.jpg"]})
        items.append({"id": f"neg-{i:02}-b", "kind": "singleton", "files": [f"negatives/n{i:02}_b.jpg"]})

    for i, hue in enumerate([0, 90]):
        files = make_video_pair(out / "video", i, hue)
        items.append({"id": f"video-{i:02}", "kind": "video", "files": files})

    # negative videos: hue-shifted copies of the same test pattern (hard) and
    # structurally different lavfi sources (easy); all singletons.
    video_neg = out / "video"
    video_neg.mkdir(parents=True, exist_ok=True)
    extra = [
        ("neg_hue30.mp4", "testsrc2=size=640x360:rate=25:duration=2", "hue=h=30"),
        ("neg_hue150.mp4", "testsrc2=size=640x360:rate=25:duration=2", "hue=h=150"),
        ("neg_hue240.mp4", "testsrc2=size=640x360:rate=25:duration=2", "hue=h=240"),
        ("neg_smpte.mp4", "smptehdbars=size=640x360:rate=25:duration=2", None),
        ("neg_mandel.mp4", "mandelbrot=size=640x360:rate=25", None),
    ]
    for i, (name, src, filt) in enumerate(extra):
        target = video_neg / name
        cmd = [
            "ffmpeg", "-v", "error", "-y",
            "-f", "lavfi", "-i", src,
        ]
        if filt:
            cmd += ["-vf", filt]
        cmd += ["-t", "2", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "24", str(target)]
        subprocess.run(cmd, check=True)
        items.append({"id": f"neg-video-{i:02}", "kind": "singleton", "files": [f"video/{name}"]})

    labels = {"version": 1, "items": items}
    (out / "labels.json").write_text(json.dumps(labels, indent=2) + "\n")
    count = sum(len(it["files"]) for it in items)
    print(f"wrote {out}: {count} files, {len(items)} label items")
    return 0


if __name__ == "__main__":
    sys.exit(main())
