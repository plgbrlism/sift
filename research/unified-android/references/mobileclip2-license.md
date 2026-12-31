# MobileCLIP2 License Notes

Status: Reference notes, checked 2026-12-31. This is not legal advice. The licensing gate `G-LICENSE` is unpassed.

## Sources checked

| Source | URL | Revision or detail |
|---|---|---|
| Apple MobileCLIP2-S2 model card and LICENSE | https://huggingface.co/apple/MobileCLIP2-S2 | Hugging Face commit `72424e7025436db18f15c3eff6ee8c7c15ad4481`; license tag `apple-amlr`; file `LICENSE` |
| Apple MobileCLIP repository README and LICENSE_MODELS | https://github.com/apple/ml-mobileclip | README license section names MIT for code, Apple ML Research Model TOU for models, CC-BY-NC-ND for data |
| Converted ONNX export, S2 | https://huggingface.co/RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX | Hugging Face commit `5ee5cc157edb6159c20e8d72b14a1a59feea3310`; license tag `apple-amlr`; README says adapted from `timm/MobileCLIP2-S2-OpenCLIP`, which is adapted from Apple's model |
| Converted ONNX export, S0 | https://huggingface.co/RuteNL/MobileCLIP2-S0-OpenCLIP-ONNX | License tag `apple-amlr`; optional model only |

These are facts from the public license text and model cards. They do not decide whether a particular sift release is permitted.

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
- The exact license of every converted artifact or quantized variant the project might use.
- The license and notice terms for ONNX Runtime binaries and the `ort`/`open_clip_inference` dependency graph in the Android APK.
- F-Droid policy on an app that works without weights and lets the user import them, and on ONNX Runtime libraries in the build.
- Whether the chosen model source's terms have changed since 2026-12-31. Re-check before every release.

## References

- Apple model license text: https://huggingface.co/apple/MobileCLIP2-S2/blob/main/LICENSE
- Apple repository license summary: https://github.com/apple/ml-mobileclip#license
- ONNX export model card: https://huggingface.co/RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX
- Sift design that uses these boundaries: [../09-mobileclip2.md](../09-mobileclip2.md)
