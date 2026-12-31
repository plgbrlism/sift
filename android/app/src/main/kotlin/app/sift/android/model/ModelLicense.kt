package app.sift.android.model

/**
 * MobileCLIP2 models and their non-code license metadata.
 *
 * The model files are not part of sift. This metadata is used to show the
 * license, attribute the source, and gate import and semantic mode behind an
 * explicit acceptance of the Apple Machine Learning Research Model License.
 */
const val APPLE_MODEL_LICENSE_NAME = "Apple Machine Learning Research Model License"
const val APPLE_MODEL_LICENSE_ID = "apple-amlr"
const val APPLE_MODEL_LICENSE_SHA256 =
    "30c59d255d2b4075ba11b81ce5aa0109c28d28138d66d52f7f5d8cbba814df8b"

/** Required attribution wording from the Apple license. */
const val APPLE_MODEL_ATTRIBUTION =
    "Apple Machine Learning Research Model is licensed under the Apple Machine Learning Research Model License Agreement."

const val APPLE_MODEL_RESEARCH_PURPOSES_NOTICE =
    "This license permits use, copy, modification, distribution, and creation of Model Derivatives only for Research Purposes. " +
        "Research Purposes means non-commercial scientific research and academic development. " +
        "It excludes commercial exploitation, product development, and use in a commercial product or service."

const val APPLE_MODEL_MODIFICATION_NOTICE =
    "The ONNX files are adapted from Apple's model through an OpenCLIP checkpoint and ONNX conversion. " +
        "sift does not modify model files. Model files are not included with sift. " +
        "This model is not covered by sift's Apache-2.0 license."

const val APPLE_MODEL_CONSENT_COPY =
    "I have read the license and understand this model is for Research Purposes only."

const val APPLE_MODEL_CONSENT_WARNING =
    "Importing a model does not grant permission to redistribute it or use it in a commercial product or service. " +
        "sift grants no rights to the model."

enum class MobileClip2Model(
    val modelId: String,
    val displayName: String,
    val sourceName: String,
    val sourceUrl: String,
    val sourceRevision: String,
    val baseName: String,
    val baseUrl: String,
    val baseRevision: String,
    val originalName: String,
    val originalUrl: String,
    val originalRevision: String,
) {
    S2(
        modelId = "RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX",
        displayName = "MobileCLIP2-S2",
        sourceName = "RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX",
        sourceUrl = "https://huggingface.co/RuteNL/MobileCLIP2-S2-OpenCLIP-ONNX",
        sourceRevision = "5ee5cc157edb6159c20e8d72b14a1a59feea3310",
        baseName = "timm/MobileCLIP2-S2-OpenCLIP",
        baseUrl = "https://huggingface.co/timm/MobileCLIP2-S2-OpenCLIP",
        baseRevision = "ac6b37c8fc40b62b623d09ed228a6f0c9bc29fe6",
        originalName = "apple/MobileCLIP2-S2",
        originalUrl = "https://huggingface.co/apple/MobileCLIP2-S2",
        originalRevision = "72424e7025436db18f15c3eff6ee8c7c15ad4481",
    ),
    S0(
        modelId = "RuteNL/MobileCLIP2-S0-OpenCLIP-ONNX",
        displayName = "MobileCLIP2-S0",
        sourceName = "RuteNL/MobileCLIP2-S0-OpenCLIP-ONNX",
        sourceUrl = "https://huggingface.co/RuteNL/MobileCLIP2-S0-OpenCLIP-ONNX",
        sourceRevision = "2a4361b87cd76f8493625cc31f36031ee9d52110",
        baseName = "timm/MobileCLIP2-S0-OpenCLIP",
        baseUrl = "https://huggingface.co/timm/MobileCLIP2-S0-OpenCLIP",
        baseRevision = "095906d28bf54d7584dc411e8ffe448f34289e05",
        originalName = "apple/MobileCLIP2-S0",
        originalUrl = "https://huggingface.co/apple/MobileCLIP2-S0",
        originalRevision = "3136ea51c8ed56b9f9abfab04cb816735aaad6cb",
    );

    /**
     * Binds an acceptance to the exact model, license text, and source
     * revisions shown to the user. Any change invalidates old acceptance.
     */
    val noticeVersion: String
        get() = listOf(
            APPLE_MODEL_LICENSE_SHA256,
            sourceRevision,
            baseRevision,
            originalRevision,
        ).joinToString(":")
}

data class ModelLicenseConsent(
    val modelId: String,
    val noticeVersion: String,
    val acceptedAtEpochMs: Long,
)

fun acceptanceFor(
    model: MobileClip2Model,
    acceptedAtEpochMs: Long,
): ModelLicenseConsent = ModelLicenseConsent(
    modelId = model.modelId,
    noticeVersion = model.noticeVersion,
    acceptedAtEpochMs = acceptedAtEpochMs,
)

fun hasCurrentModelConsent(
    model: MobileClip2Model,
    consent: ModelLicenseConsent?,
): Boolean = consent != null &&
    consent.modelId == model.modelId &&
    consent.noticeVersion == model.noticeVersion
