# MobileCLIP2 License Notes

Status: Reference notes, checked 2026-12-31. This is not legal advice. The licensing gate `G-LICENSE` is unpassed.

## Sources checked

Checked 2026-12-31.

| Source | URL | Revision or detail |
|---|---|---|
| Apple MobileCLIP2-S2 model card and LICENSE | https://huggingface.co/apple/MobileCLIP2-S2 | Hugging Face commit `72424e7025436db18f15c3eff6ee8c7c15ad4481`; license tag `apple-amlr`; file `LICENSE`, SHA-256 `30c59d255d2b4075ba11b81ce5aa0109c28d28138d66d52f7f5d8cbba814df8b` |
| Apple MobileCLIP2-S0 model card and LICENSE | https://huggingface.co/apple/MobileCLIP2-S0 | Hugging Face commit `3136ea51c8ed56b9f9abfab04cb816735aaad6cb`; license tag `apple-amlr` |
| Apple MobileCLIP repository README and LICENSE_MODELS | https://github.com/apple/ml-mobileclip | Commit `48faa0fea4b08d74188b3841771aca6ff2c92852`; README license section names MIT for code, Apple ML Research Model TOU for models, CC-BY-NC-ND for data; `LICENSE_MODELS` matches the Hugging Face `LICENSE` SHA-256 above |
| OpenCLIP checkpoint, S2 | https://huggingface.co/timm/MobileCLIP2-S2-OpenCLIP | Commit `ac6b37c8fc40b62b623d09ed228a6f0c9bc29fe6`; license tag `apple-amlr`; README says weights are adapted from Apple with OpenCLIP configs and weight naming |
| Converted ONNX export, S2 | https://huggingface.co/RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX | Hugging Face commit `5ee5cc157edb6159c20e8d72b14a1a59feea3310`; license tag `apple-amlr`; README says export of `timm/MobileCLIP2-S2-OpenCLIP` |
| Converted ONNX export, S0 | https://huggingface.co/RuteNL/MobileCLIP2-S0-OpenCLIP-ONNX | Hugging Face commit `2a4361b87cd76f8493625cc31f36031ee9d52110`; license tag `apple-amlr`; optional model only |
| ONNX Runtime license | https://github.com/microsoft/onnxruntime/blob/v1.31.0/LICENSE | Tag `v1.31.0`; MIT License, SHA-256 `2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c` |
| ONNX Runtime third-party notices | https://github.com/microsoft/onnxruntime/blob/v1.31.0/ThirdPartyNotices.txt | Tag `v1.31.0`; 338,088 bytes, SHA-256 `143764b952fdb1a7c69ce653bfba74a7744d6a8a573bfb73e235fba356c83de3`; marked "Do Not Translate or Localize" |

These are facts from the public license text and model cards. They do not decide whether a particular sift release is permitted.

## Written license check, 2026-12-31

This check records facts and unresolved questions. It does not pass `G-LICENSE`.

### Weight and derivative terms

- The Apple license grants a personal, non-exclusive, worldwide, non-transferable, royalty-free, revocable, limited license to use, copy, modify, distribute, and create Model Derivatives "exclusively for Research Purposes."
- "Research Purposes" means "non-commercial scientific research and academic development activities" and expressly does not include "commercial exploitation, product development or use in any commercial product or service."
- A free or open-source sift release is still product development. The public text gives no exception for research tools, consumer media organization, or user-imported weights. sift has no written permission for this use.
- The Model Derivative chain is `apple/MobileCLIP2-S2` to `timm/MobileCLIP2-S2-OpenCLIP` to `RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX`. Both public model cards keep the `apple-amlr` license tag. Conversion to ONNX and OpenCLIP config/weight naming are modifications under the license definition and do not create a new license.
- sift does not modify model files during import and does not bundle weights. It still uses the model as part of its Smart groups feature.
- The license does not clearly grant rights to model outputs such as embeddings, classifications, or groups. Its warranty clause mentions outputs, but the grant covers the model and Model Derivatives. Whether outputs may be used outside Research Purposes remains unresolved.
- The license is revocable. On termination the user must stop use and delete all copies. The app's model deletion path must remain usable, but sift cannot ensure deletion of external copies.
- sift's Apache-2.0 license covers sift code and documentation only. It does not cover the model, ONNX export, or any derivative.

### Redistribution conditions

Current sift release rules forbid placing model files in the APK, CLI archive, git tree, or release assets. sift therefore does not trigger the redistribution clause today.

If redistribution ever occurs, the distributor must provide a copy of the full agreement, include the exact attribution, clearly identify the files as Model Derivatives, disclose the modifications, stay within Research Purposes, and avoid using Apple names or marks to endorse the derivative. The required attribution is:

> Apple Machine Learning Research Model is licensed under the Apple Machine Learning Research Model License Agreement.

The app shows the full license, source attribution, and this notice even though it does not redistribute the weights. This is transparency, not a new license grant.

### ONNX Runtime

The semantic dependency graph in `Cargo.lock` contains `open_clip_inference 0.5.0` (MIT), `ort` and `ort-sys 2.0.0-rc.15` (MIT OR Apache-2.0), and `usearch 2.26.6` (Apache-2.0). `hf-hub 1.0.0` (Apache-2.0) must not be present in Android 1.0.

`ort-sys` with `download-binaries` fetches `aarch64-linux-android+nnapi` ONNX Runtime 1.31.0 from `https://cdn.pyke.io/0/pyke:ort-rs/ms@1.31.0/aarch64-linux-android+nnapi.tar.lzma2`. The archive contains `libonnxruntime.a`; its build string reports `rel-1.31.0` and commit `402979a`.

ONNX Runtime 1.31.0 is MIT. A binary distribution also needs the Microsoft copyright and permission notice plus `ThirdPartyNotices.txt`. The notices file must be shipped verbatim and not translated. The app About screen exposes both documents from assets.

### F-Droid

- F-Droid Inclusion Policy requires app code and bundled dependencies to be free software. sift's app dependencies are permissively licensed, and no model weights are bundled.
- The policy does not specifically address optional user-imported model files under a non-free research license. F-Droid maintainers make the final Anti-Feature and inclusion decision. No written ruling exists.
- The current `ort-sys` `download-binaries` path downloads a prebuilt archive from `cdn.pyke.io` during the build. It is not source compilation or a trusted Maven artifact. F-Droid builds need a source-built ONNX Runtime, a trusted Maven artifact such as `com.microsoft.onnxruntime:onnxruntime-android:1.31.0` (MIT according to its POM), or a build without semantic mode. `G-FDROID` remains unpassed.
- Android 1.0 has no `INTERNET` permission and no model downloader. Local import does not need that permission.

### App notice and consent copy

The app uses these exact strings, backed by the license and source assets:

- License: Apple Machine Learning Research Model License (`apple-amlr`).
- Attribution: "Apple Machine Learning Research Model is licensed under the Apple Machine Learning Research Model License Agreement."
- Research limit: "This license permits use, copy, modification, distribution, and creation of Model Derivatives only for Research Purposes. Research Purposes means non-commercial scientific research and academic development. It excludes commercial exploitation, product development, and use in a commercial product or service."
- Modification and source limit: "The ONNX files are adapted from Apple's model through an OpenCLIP checkpoint and ONNX conversion. sift does not modify model files. Model files are not included with sift. This model is not covered by sift's Apache-2.0 license."
- Consent: "I have read the license and understand this model is for Research Purposes only."
- Consent warning: "Importing a model does not grant permission to redistribute it or use it in a commercial product or service. sift grants no rights to the model."

The model setup screen requires this acknowledgement before import or enabling Smart groups. Consent is stored in app preferences with the model id and a notice version covering the license SHA-256, Apple model revision, OpenCLIP export revision, and ONNX export revision. Any change invalidates the consent. Consent is not written to library state and does not make product use permitted.

## What each license covers

- **MobileCLIP2 research code** in `apple/ml-mobileclip`: MIT per its README.
- **MobileCLIP2 trained model weights and related materials**: Apple Machine Learning Research Model License (`apple-amlr`). The Hugging Face model card metadata identifies `apple-amlr` and the repository contains the LICENSE text.
- **Training data shown in the Apple repository README**: CC-BY-NC-ND 4.0. sift does not distribute that data. This note does not analyze the dataset terms further.
- **`open_clip_inference`, `ort`, ONNX Runtime, and other code**: separate code licenses. A permissive code license does not change the model weight license.
- **RuteNL ONNX export**: tagged `apple-amlr`. Its README says it is adapted from Apple's MobileCLIP2. The conversion and repackaging are not a new license grant.

## Key terms in the Apple Machine Learning Research Model License

The following points summarize the license text checked on 2026-12-31.

- The license is **personal, non-exclusive, worldwide, non-transferable, royalty-free, revocable, and limited**.
- It permits use, copy, modification, distribution, and creation of **Model Derivatives exclusively for Research Purposes**.
- **Research Purposes** means non-commercial scientific research and academic development activities, such as experimentation, analysis, and testing done only to advance scientific knowledge and research.
- Research Purposes **does not include commercial exploitation, product development, or use in any commercial product or service**.
- **Model Derivatives** include models or other artifacts created by modifications, improvements, adaptations, alterations to architecture, algorithm, or training processes, or by retraining or fine-tuning. Every Model Derivative is also limited to Research Purposes.
- If a person redistributes the model or a Model Derivative, they must provide a copy of the agreement to the recipient and provide the required attribution notice: “Apple Machine Learning Research Model is licensed under the Apple Machine Learning Research Model License Agreement.”
- A Model Derivative must be clearly identified as a derivative. The redistributor must disclose the modifications and changes.
- Apple's name, trademarks, service marks, and logos must not be used to endorse or promote a Model Derivative or suggest a relationship with Apple.
- Apple may terminate the agreement for breach. After termination, the user must stop using the model and Model Derivatives and delete copies.
- The model and outputs are provided “AS IS”, with disclaimers and liability limits.

## What this means for ONNX and other conversions

- Converting `mobileclip2_s2.pt` to ONNX, changing tensor names, reparameterizing, quantizing, pruning, or packaging the weights is an adaptation of the model.
- The converted files remain subject to the Apple model license. The license tag on the RuteNL ONNX model is still `apple-amlr`.
- A redistributor of the ONNX files must meet the Research Purposes limit, include the agreement, provide the required attribution, and identify the files as Model Derivatives with changes disclosed.
- A conversion does not create a new commercial right and does not replace the Apple license with the license of the conversion script or the sift repository.
- Conversion scripts and `open_clip_inference` code can have their own licenses. Those licenses do not cover the weights.

## Open-source license of sift is separate

sift's Apache-2.0 license covers sift code and documentation. It does not grant rights to MobileCLIP2 weights, ONNX exports, or model derivatives. The project must not state or imply that MobileCLIP2 weights are Apache-2.0, MIT, or freely usable in a commercial product.

## Release boundary for sift 1.0

These are planning rules. They are not findings that the license permits product use.

- MobileCLIP2 is the intended semantic model. The owner selected it and selected MobileCLIP2-S2 as the Android default.
- Do not put model weight files in the APK, CLI release archive, git repository, or release assets.
- Do not add an Android model downloader in 1.0. Android uses explicit local import and has no `INTERNET` permission.
- The Android model setup and About page must show the model name, source, license name, and research-purpose notice before semantic mode is enabled. Show that modification and conversion information is available from the model source.
- The CLI `sift models fetch` command is an explicit user-requested download. It must show the model license and attribution before download. It must not imply that sift grants weight rights.
- A commercial product release that uses MobileCLIP2 weights, or a release whose use is not limited to Research Purposes, is not covered by the terms of the model license as checked. It requires separate permission or a different model. This must be resolved before release; do not assume permission.
- Even a free or open-source app release can be product use. Do not mark `G-LICENSE` passed because the app source is open source or because the model is only imported by the user.
- If the gate cannot be resolved, release builds must omit the MobileCLIP2 feature and tell the user why. That is a scope change and needs an owner decision. Do not replace the model or add a network downloader to avoid the gate.

## Items still unverified

- Whether a separate Apple commercial or redistribution license is available for sift 1.0.
- Whether sift's product use, including a free open-source release, can qualify as Research Purposes for the Apple license.
- Whether embeddings, labels, and clusters generated from the model may be used outside Research Purposes. The license does not clearly grant output rights.
- Whether device validation using the weights counts as product-development use before a license determination exists.
- The exact license of every converted artifact or quantized variant the project might use. The S2 and S0 ONNX exports checked here are tagged `apple-amlr`.
- F-Droid's written ruling on an app that works without weights, lets the user import them, and includes ONNX Runtime code.
- The F-Droid build path for ONNX Runtime 1.31.0 and `usearch`. ONNX Runtime license and notice terms are known, but the current `ort-sys` CDN download does not satisfy the build policy.
- Whether a later ONNX Runtime version, model source revision, or license text changes the notice. Re-check before every release.
- The CLI `sift models fetch` path still lacks a license and attribution view before download. It is required by `SEM-12` and remains part of `G-LICENSE`.

## References

- Apple model license text: https://huggingface.co/apple/MobileCLIP2-S2/blob/main/LICENSE
- Apple repository license summary: https://github.com/apple/ml-mobileclip#license
- ONNX export model card: https://huggingface.co/RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX
- Sift design that uses these boundaries: [../09-mobileclip2.md](../09-mobileclip2.md)
