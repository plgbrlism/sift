# MobileCLIP2 Semantic Support

Status: Owner decisions finalized 2026-12-31. MobileCLIP2-S2 is the default, local import is accepted, and model licensing is documented. The licensing gate and Android performance validation remain unpassed. Virtual tags and copy-only materialization are **Proposed**.

## Scope

MobileCLIP2 is included as the intended semantic model for 1.0. It supplies local visual embeddings, visual clusters, and taxonomy labels.

It does not supply captions, chat, or autonomous decisions. Qwen3-VL, llama.cpp, and the Photo Sorter VLM are out of scope.

The owner confirmed that sift retains MobileCLIP2 as the intended model. That decision does not grant or assume permission under the model's license. See [references/mobileclip2-license.md](references/mobileclip2-license.md).

## Current sift baseline

- Opt-in Cargo feature `semantic`, off by default.
- CLI default model: `RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX`, about 405 MB. S0 is about 305 MB. S3 is about 1.0 GB.
- `open_clip_inference` uses ONNX Runtime through `ort`. `usearch` stores an HNSW index.
- `models fetch` downloads nine files through Hugging Face Hub only when called. Normal commands never download.
- Images decode in Rust. Videos use `ffmpeg` keyframes at 20%, 50%, and 80% (one frame at 50% for clips shorter than 3 seconds).
- Embeddings are f16 and keyed by `(model_id, content_hash)`. Taxonomies are TOML files with prompts and examples.
- `cluster` copies members into `Groups/<cluster-id>/...`. `organize` copies or hardlinks classified media into `Tags/...`. Both journal the created files and can be undone.

## Target semantic model

### Model choice

- **SEM-01:** Support MobileCLIP2 ONNX models through the current `open_clip_inference` path. Do not add a second class of generative model.
- **SEM-02:** MobileCLIP2-S2 is the default model on the CLI and Android. S0 is optional only. The app must never silently downgrade from S2 to S0.
- **SEM-03:** S0 can be selected only by an explicit user action. The app must show a clear change of model id, expected storage, and expected memory use. A model change starts a separate embedding and tag data set. Do not reuse S2 vectors for S0 or the reverse.
- **SEM-04:** Do not make model size an automatic device policy. If S2 fails import, memory, performance, or stability validation, semantic mode stays unavailable or is omitted from the release. Do not switch to S0 without a user choice or owner decision.
- **SEM-05:** Store the model id with every embedding, classification, cluster, and tag set. Changing the model creates a new data set. It never mixes vectors from two models.
- **SEM-06:** Store `recipe_id` with embeddings and perceptual data. Examples: `rust-image-v1`, `android-frames-v1`, `ffmpeg-v1`. A recipe change creates new rows. Exact dedup is unaffected.

### Model delivery

**Accepted:** Android 1.0 uses explicit local model import. It has no in-app downloader and no `INTERNET` permission.

- **SEM-07:** The Android app has no code path that downloads model files or other remote content.
- **SEM-08:** The model setup screen explains how to obtain the model files on another device or in a browser, save them to local storage, and import the folder or archive. It names the model, source, file count, expected size, license, and verification method.
- **SEM-09:** Import copies or reads the user-selected files into app cache or another user-selected local model folder. The model is cache data, not library state. A failed or canceled import leaves no partial model enabled.
- **SEM-10:** Import validates all nine required files and a checksum manifest. It rejects a partial model, a wrong model id, or unexpected files.
- **SEM-11:** No sorting, scanning, dedup, review, undo, or date mode may require the model or the network.
- **SEM-12:** No model files are put in the APK, CLI release archive, git repository, or release assets. The CLI keeps an explicit `sift models fetch` command for desktop use. The CLI fetch shows the model license and attribution before it starts.
- **SEM-13:** Deleting a model or cache never deletes user plans, tags, or media.
- **SEM-14:** The Android About and model setup screens show the model license name and research-purpose notice. The user must accept the notice before semantic mode is enabled.

### Licensing boundary

The following facts come from the public model licenses checked on 2026-12-31. They are recorded in [references/mobileclip2-license.md](references/mobileclip2-license.md).

- The Apple MobileCLIP2 model card identifies the weights license as `apple-amlr` (Apple Machine Learning Research Model License).
- The license grants use, copy, modification, distribution, and creation of Model Derivatives **exclusively for Research Purposes**. It defines Research Purposes as non-commercial scientific research and academic development. It excludes commercial exploitation, product development, and use in any commercial product or service.
- Model Derivatives include adaptations and modified models. Every derivative is also limited to Research Purposes.
- Redistribution of the model or a Model Derivative is limited to Research Purposes. It requires a copy of the agreement, the required attribution notice, and identification of the derivative with disclosure of changes. Apple's names and marks cannot be used to endorse the derivative.
- The license is revocable. The Apple ML MobileCLIP repository lists code as MIT, models under the Apple ML Research Model TOU, and data under CC-BY-NC-ND. The code license does not cover weights.
- The RuteNL ONNX exports used by sift are marked `apple-amlr` and are adapted from Apple's model. Conversion to ONNX, reparameterization, quantization, or repackaging does not remove the weight restrictions. The ONNX files are not relicensed by the conversion script or by sift's Apache-2.0 license.
- A commercial-use release, or a release that is not limited to Research Purposes, is not covered by these terms as checked. It needs separate permission or a different model. Do not state or imply that commercial use is allowed.

**License is not a passed gate.** `G-LICENSE` stays unpassed until a written determination or permission covers the actual release. If the gate fails, the semantic integration is omitted from release builds; the owner must decide on a scope change. Do not add a downloader, bundle weights, or switch models to avoid the gate.

## Android model storage and import

- Store imported model files in the app cache or in a user-selected local model folder. Models are cache data, not library state.
- If a library is moved to another device, embeddings stay in the rebuildable catalog cache when present. The new device must import the same model to use them. It must keep the original model id and recipe id.
- A model import result is saved in app preferences with the model id, recipe id, file checksums, and license acceptance time. It is not a library mutation.
- The Android app has no download button in 1.0.
- The import screen accepts a folder or archive selected through the system file picker. The import job runs in the foreground service for large files and reports copy progress. Cancel leaves the previous model state intact.

## Android semantic pipeline

### Images

1. Rust core reads file bytes and computes BLAKE3.
2. Rust attempts its native decoder.
3. If Rust cannot decode HEIC or AVIF, the Android adapter decodes a bounded image with the platform API and writes a normalized RGB image to a cache file.
4. Rust applies the model preprocessing and inference.
5. Rust stores the embedding with `model_id` and `recipe_id`.

For photos decoded natively, the Android adapter is not called. This keeps the common JPEG and PNG path single-source.

### Videos

1. Rust core gets duration from the container parser when possible, or from the adapter.
2. The Android adapter extracts frames at 20%, 50%, and 80% (50% only for clips under 3 seconds). It writes normalized frames to cache.
3. Rust applies the model preprocessing and inference.
4. Rust stores frame embeddings and a mean embedding with the Android recipe id.

Android extraction must use a documented frame recipe. The first implementation can use `MediaMetadataRetriever.getFrameAtTime` with a tested seek policy. Do not promise frame-exact parity with ffmpeg. Show video counts separately in test reports.

### Batching and limits

- Bound decode memory. Use a batch size and worker count that fit low-memory phones.
- Use a bounded cache. Each frame cache entry is keyed by content hash, frame index, model input size, and recipe id.
- A failed file records a per-item error and does not stop the batch.
- Semantic indexing is resumable by content hash and recipe id.
- No full video transcode. Extract only the needed frames.
- On Android, S2 is the default and must pass real-device validation. S0 is an optional explicit model, not a fallback.

## Virtual tags and visual groups

The target treats semantic results as views first.

- **SEM-15:** Visual clusters and taxonomy labels are stored as library data. They appear as virtual tags or smart albums in the Android app and CLI. They do not move files.
- **SEM-16:** A semantic view can be opened as a photo grid. The user can filter by tag or cluster, select files, and create a normal sort plan from the selection if the mode supports selection.
- **SEM-17:** A virtual tag is not a folder. Renaming a tag changes a label. It does not move a file.
- **SEM-18:** Cluster ids are stable for a given sorted member hash list, as in current sift. If membership changes, the cluster id changes. A tag set has a saved membership list or a saved query with its model and taxonomy versions.
- **SEM-19:** A user taxonomy is stored in `Sift/.sift/taxonomy.toml`. The Android app can edit names, prompts, and example selections. The CLI uses the same file. A taxonomy change increments the library revision if it is used by a saved view or materialization plan.

### Taxonomy UI

- **SEM-20:** The Android semantic screen starts with a short purpose statement: `Group photos by visual similarity. Results stay on this phone.`
- **SEM-21:** The first screen is the model setup state:
  - **No model:** explain how to import. Show model id, size, source, and license notice.
  - **Model ready:** show `Index photos`.
  - **Indexing:** show real progress and **Stop after current batch**.
  - **Indexed:** show counts for images, videos, and groups.
- **SEM-22:** Do not block the date workflow on semantics. Semantic setup is under **More ways to sort** or a **Smart groups** entry, not the primary Library home action.
- **SEM-23:** The default starter taxonomy can have a few broad labels. Do not ship a giant fixed taxonomy. The user can add tags with a name and examples.
- **SEM-24:** A tag example selection copies no files. It records library-relative source paths and hashes. If the source changes or moves, the plan reports a stale prototype and asks for re-selection.

## Materialization

Existing sift `cluster` and `organize` create copies or links. The target keeps that ability but makes it explicit.

- **SEM-25:** **Save as folders** creates a materialization plan. It lists each source, destination, action (`copy` or `link`), byte cost, and conflict checks.
- **SEM-26:** Materialization writes only below `Sift/Groups` or `Sift/Tags`. It never moves source media.
- **SEM-27:** The plan shows that the source stays in place and that extra disk space may be used. Hard links show zero extra content bytes but may not work on Android shared storage. Use copy when a link is not supported.
- **SEM-28:** Undo of materialization removes only files created by that plan. It verifies the expected hash or link before removal. It never removes source files.
- **SEM-29:** Materialization is off by default. Virtual views are the default result.

## CLI surface

Keep the existing commands and add a plan flow:

```text
sift models fetch [--model ID]                    # CLI only, explicit network
sift embed [--model ID] [--limit N] [--batch-size N]
sift taxonomy init [--file FILE]
sift classify [--taxonomy FILE] [--model ID]
sift groups list [--model ID]
sift tags list [--taxonomy FILE] [--model ID]
sift plan create --library L --mode materialize-tags --taxonomy FILE
sift plan apply PLAN
```

- The CLI default model remains MobileCLIP2-S2. Android default is also S2. S0 is optional only.
- Current `cluster` and `organize` commands can remain as explicit CLI staging/copy commands during 1.0. Do not make Android use their implicit copy behavior without a review screen.
- JSON reports include `model_id`, `recipe_id`, counts, errors, and `taxonomy_hash`.
- The CLI `--model-dir` and Android model folder are separate unless the user points them at the same folder. No Android command reads the CLI cache automatically.
- Legacy `dates.plan.json` is not used for semantic plans. New materialization plans use the new sort plan schema under `.sift/plans/`.

## Build gates

| Gate | Must prove | If it fails |
|---|---|---|
| G-ONNX | On real Android arm64 hardware and API 30+, MobileCLIP2-S2 runs through `open_clip_inference`, `ort`, and ONNX Runtime with no runtime download. Record latency, peak memory, and stability on the agreed device tiers. | Do not enable Android semantic mode. S0 is not a silent fallback. A scope change needs an owner decision. |
| G-USEARCH | `usearch` builds for Android arm64 with the NDK and passes a device search test. | Use a compatible replacement behind the same result model, or disable semantic mode. |
| G-FORMAT | HEIC and AVIF decode through the Android adapter into a frame recipe. | Report unsupported semantic inputs. Keep exact dedup. |
| G-VIDEO | Keyframe extraction works for MP4, MOV, 3GP, MKV, and WebM on device where supported. | Report unsupported inputs. Keep date sort and exact dedup. |
| G-LICENSE | A written check of MobileCLIP2 weight terms, ONNX derivative terms, ONNX Runtime notices, and F-Droid/GitHub distribution shows the release is permitted, or separate permission is obtained. | Block release of the semantic feature until resolved. Do not assume conversion or open-source status grants permission. |
| G-MEMORY | S2 meets the agreed phone memory budget without process instability or repeated kills. | Do not enable S2 on the failing device tier or lower the scope without an owner decision. Explicit S0 remains a separate user option. |

Do not implement a second embedding runtime to avoid a gate. Change the scope or pass the gate.

## Tests

- Model import validates all required files and rejects a partial folder.
- Model import rejects a checksum mismatch and leaves the previous model state intact.
- The Android manifest has no `INTERNET` permission.
- The Android model setup and About screens show the model license and research-purpose notice before enabling semantic mode.
- Embedding key separates two models and two recipes.
- S2 is the default model on CLI and Android. A test must prove that S0 is used only after an explicit selection and that no error path falls back to S0.
- An engine with no model can still scan, sort dates, dedup exact copies, and undo.
- A virtual group opens without moving files.
- A materialization plan shows expected copy size. Apply creates only `Groups` or `Tags` files. Undo removes only created files.
- A source file changed during materialization is refused.
- No network call occurs during sort, apply, index, cluster, tag, or undo.
- No model weight file appears in the APK or CLI release archive.
- A 100-image fixture produces stable cluster output on CLI. Android records its different recipe id when frames differ.
- A device validation record exists for S2 before any Android semantic release claim.
