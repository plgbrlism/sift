package app.sift.android

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class ManifestPolicyTest {
    private val manifest = File("src/main/AndroidManifest.xml").readText()

    @Test
    fun manifestHasNoInternetPermissionAndNoDownloader() {
        assertFalse(manifest.contains("android.permission.INTERNET"))
        assertFalse(manifest.contains("DOWNLOAD"))
    }

    @Test
    fun manifestDoesNotLockOrientation() {
        assertFalse(manifest.contains("screenOrientation"))
    }

    @Test
    fun manifestKeepsApprovedPermissionsAndForegroundService() {
        val permissions = Regex("android:name=\"(android.permission.[^\"]+)\"")
            .findAll(manifest)
            .map { it.groupValues[1] }
            .toSet()
        assertTrue(
            permissions == setOf(
                "android.permission.MANAGE_EXTERNAL_STORAGE",
                "android.permission.FOREGROUND_SERVICE",
                "android.permission.FOREGROUND_SERVICE_SPECIAL_USE",
                "android.permission.POST_NOTIFICATIONS",
                "android.permission.WAKE_LOCK",
            ),
        )
        assertTrue(manifest.contains("android:allowBackup=\"false\""))
        assertTrue(manifest.contains("SiftJobService"))
        assertTrue(manifest.contains("foregroundServiceType=\"specialUse\""))
        assertTrue(manifest.contains("PROPERTY_SPECIAL_USE_FGS_SUBTYPE"))
    }
}
