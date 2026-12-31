package app.sift.android.model

import android.content.Context

/** Stores model license acceptance in app preferences, never in library state. */
class ModelConsentStore(context: Context) {
    private val preferences = context.getSharedPreferences(PREFERENCES_NAME, Context.MODE_PRIVATE)

    fun consentFor(model: MobileClip2Model): ModelLicenseConsent? {
        val modelId = preferences.getString(key(model, "model_id"), null) ?: return null
        val noticeVersion = preferences.getString(key(model, "notice_version"), null) ?: return null
        val acceptedAt = preferences.getLong(key(model, "accepted_at"), 0L)
        if (acceptedAt <= 0L) return null
        return ModelLicenseConsent(modelId, noticeVersion, acceptedAt)
    }

    fun recordAcceptance(model: MobileClip2Model, acceptedAtEpochMs: Long = System.currentTimeMillis()) {
        val consent = acceptanceFor(model, acceptedAtEpochMs)
        preferences.edit()
            .putString(key(model, "model_id"), consent.modelId)
            .putString(key(model, "notice_version"), consent.noticeVersion)
            .putLong(key(model, "accepted_at"), consent.acceptedAtEpochMs)
            .apply()
    }

    private fun key(model: MobileClip2Model, field: String): String = "model.${model.name}.$field"

    private companion object {
        const val PREFERENCES_NAME = "model_license_consent"
    }
}
