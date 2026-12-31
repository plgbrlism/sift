package app.sift.android.model

import android.content.Context

object ModelLicenseNotice {
    const val PREF_NAME = "sift_ml_spike"
    const val KEY_ACCEPTED_AT = "license_accepted_at_ms"
    const val LICENSE_NAME = "Apple Machine Learning Research Model License (apple-amlr)"
    const val NOTICE =
        "MobileCLIP2 weights and ONNX derivatives are licensed under the Apple Machine Learning " +
            "Research Model License (apple-amlr), limited to Research Purposes only. It excludes " +
            "commercial use and product development. No model weights are included or downloaded."

    fun acceptedAt(context: Context): Long =
        context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE)
            .getLong(KEY_ACCEPTED_AT, 0L)

    fun recordAcceptance(context: Context, epochMs: Long) {
        context.getSharedPreferences(PREF_NAME, Context.MODE_PRIVATE)
            .edit()
            .putLong(KEY_ACCEPTED_AT, epochMs)
            .apply()
    }
}
