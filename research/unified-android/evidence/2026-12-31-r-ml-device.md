# Android 14 ML Spike Device Results

Date: 2026-12-31. Device: Infinix X6711, Android 14 / API 34, arm64-v8a, 8 GB RAM. App: `app.sift.android` debug spike, no `INTERNET` permission, local S2/S0 import only.

Raw artifacts: `evidence/r-ml-2026-12-31-android14/` (`ml-report.json`, `usearch-report.json`, `instrumentation-60s.txt`).

## Result

Partial pass. S2 loads and embeds on the real device; usearch and video extraction pass. AVIF is unsupported by the device `ImageDecoder`, so the ML test fails on `photo-0.avif`. Full 30-minute soak was not run; this run used a 60-second soak.

## S2 measurement (local 386 MiB model, no weights in APK)

- Model load: 439 ms, 512-dim vectors, recipe `rust-image-v1`.
- Image inference latency, `rust-image-v1`: p50 676 ms (batch 1), 814 ms (batch 4), 981 ms (batch 8). Video-frame recipe p50 918 ms (batch 1), 781 ms (batch 4), 887 ms (batch 8).
- 60-second soak: 63.9 s actual, 18 batches, 72 images, 0 failures, stable.
- Memory after load: VmHWM 277,764 KiB; during batch/soak: VmHWM 650,088 KiB, PSS 464,033 KiB observed; native PSS 357,115 KiB.
- Text probe: 4 prompts, 512-dim, norm 1, 1,068 ms inference.
- HEIC (`photo-0.heic`) normalized successfully, 720x720. AVIF (`photo-0.avif`) returned `unsupported`: `ImageDecoder does not support AVIF on this device`.

## usearch

`UsearchDeviceTest` passed on device. Build 753-900 ms for 1,000 vectors, 512 dims; 50 queries, k=10; recall@10 1.0; top1 self 50/50; 0 search errors; save/load ok; search average 783-957 us; memory 16,786,688 bytes; hardware acceleration `serial, neon, neonhalf, neonsdot`. Standalone report: `usearch-report.json`.

## Video

`MediaAdapterTest` passed all video recipes on device: 3 frames each for MP4, MOV, MKV, WebM, and 1 frame for the 2-second 3GP clip. Frame count and image/video hashes were stable across repeated extraction.

## Gate impact

- G-USEARCH: **Passed 2026-12-31** on real Android arm64 device.
- G-VIDEO: **Passed 2026-12-31** for the tested MP4/MOV/3GP/MKV/WebM formats.
- G-DECODE: **Unpassed — partial**: HEIC passed; AVIF is unsupported on this device. Keep explicit unsupported reporting.
- G-ONNX: **Unpassed — partial**: S2 runs with recorded latency and memory, but only 60 s soak; 30-minute soak pending and ML test overall failed on AVIF.
- G-MEMORY: **Unpassed — partial**: peak observed VmHWM ~650 MiB, PSS ~464 MiB; agree phone budget and run 30-minute soak.
- G-LICENSE: remains unpassed and owner-deferred per D-24.

No model weights were added to git, APK, or reports. No `INTERNET` permission exists in the APK.
