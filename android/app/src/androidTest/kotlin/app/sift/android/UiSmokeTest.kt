package app.sift.android

import android.graphics.Bitmap
import android.graphics.Color
import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import android.accessibilityservice.AccessibilityService
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.io.FileOutputStream
import java.util.TimeZone

@RunWith(AndroidJUnit4::class)
class UiSmokeTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private fun shot(name: String) {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val bitmap = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot()
        val dir = File(context.getExternalFilesDir(null), "ui-smoke").apply { mkdirs() }
        val file = File(dir, "$name.png")
        FileOutputStream(file).use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        Log.i("SiftUiSmoke", "shot=$name file=${file.absolutePath} size=${bitmap.width}x${bitmap.height}")
    }


    private fun grantStorage(context: android.content.Context) {
        val command = "appops set ${context.packageName} MANAGE_EXTERNAL_STORAGE allow"
        val fd = InstrumentationRegistry.getInstrumentation().uiAutomation.executeShellCommand(command)
        ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes() }
    }

    @Test
    fun onboardingSmoke() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        context.getSharedPreferences("sift", 0).edit().clear().commit()
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.waitUntil(10_000) {
                compose.onAllNodes(androidx.compose.ui.test.hasText("Choose folder")).fetchSemanticsNodes().isNotEmpty()
            }
            compose.onNodeWithText("Choose folder").assertIsDisplayed()
            shot("01-onboarding-step1")
            shot("02-onboarding-single")
        }
    }

    @Test
    fun mainScreensSmoke() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        grantStorage(context)
        val root = File(context.filesDir, "ui-fixture").apply { deleteRecursively(); mkdirs() }
        val pictures = File(root, "Pictures").apply { mkdirs() }
        for ((name, color) in listOf("a.jpg" to Color.RED, "b.jpg" to Color.BLUE)) {
            val bmp = Bitmap.createBitmap(128, 128, Bitmap.Config.ARGB_8888)
            bmp.eraseColor(color)
            FileOutputStream(File(pictures, name)).use { bmp.compress(Bitmap.CompressFormat.JPEG, 90, it) }
        }
        val open = JSONObject(SiftNative.nativeOpen(JSONObject().put("version", 1).put("op", "library.init")
            .put("request_id", "ui-init").put("payload", JSONObject().put("root", root.absolutePath)
                .put("cache_dir", File(context.cacheDir, "sift").absolutePath)
                .put("name", "UI fixture").put("time_zone", TimeZone.getDefault().id)).toString()))
        if (!open.optBoolean("ok")) throw AssertionError(open.toString())
        context.getSharedPreferences("sift", 0).edit().clear().putString("root", root.absolutePath).commit()
        ActivityScenario.launch(MainActivity::class.java).use {
            fun waitText(text: String, timeout: Long = 20_000) {
                compose.waitUntil(timeout) {
                    compose.onAllNodes(androidx.compose.ui.test.hasText(text, substring = true))
                        .fetchSemanticsNodes().isNotEmpty()
                }
            }
            waitText("Scanned just now")
            waitText("Sort by")
            shot("03-library-home")

            compose.onNodeWithContentDescription("Misc").performClick()
            waitText("Duplicates")
            compose.onNodeWithText("Duplicates").performClick()
            waitText("Find duplicates")
            shot("04-duplicates")
            compose.onNodeWithText("Find duplicates").assertIsDisplayed()
            InstrumentationRegistry.getInstrumentation().uiAutomation
                .performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
            waitText("Misc")
            compose.onNodeWithContentDescription("Sort").performClick()
            waitText("Sort by")

            compose.onNodeWithTag("sort-button").also { runCatching { it.performScrollTo() } }.performClick()
            waitText("Apply", 20_000)
            shot("05-plan-review")
            InstrumentationRegistry.getInstrumentation().uiAutomation
                .performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
            waitText("Sort by")

            compose.onNodeWithContentDescription("Misc").performClick()
            waitText("Trash")
            compose.onNodeWithText("Trash").performClick()
            waitText("Trash is empty")
            shot("06-trash")
        }
    }


}
