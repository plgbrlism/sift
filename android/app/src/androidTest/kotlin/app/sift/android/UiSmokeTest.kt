package app.sift.android

import android.graphics.Bitmap
import android.graphics.Color
import android.util.Log
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import android.accessibilityservice.AccessibilityService
import app.sift.android.model.ModelConsentStore
import app.sift.android.model.ModelImporter
import app.sift.android.model.MobileClip2Model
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

    @Test
    fun onboardingSmoke() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        context.getSharedPreferences("sift", 0).edit().clear().commit()
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.waitUntil(10_000) {
                compose.onAllNodes(androidx.compose.ui.test.hasText("Get started")).fetchSemanticsNodes().isNotEmpty()
            }
            compose.onNodeWithText("Get started").assertIsDisplayed()
            shot("01-onboarding-step1")
            compose.onNodeWithText("Get started").performClick()
            compose.waitUntil(10_000) {
                compose.onAllNodes(androidx.compose.ui.test.hasText("How apply works")).fetchSemanticsNodes().isNotEmpty()
            }
            shot("02-onboarding-step2")
        }
    }

    @Test
    fun mainScreensSmoke() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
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
        context.getSharedPreferences("sift", 0).edit().putString("root", root.absolutePath).commit()
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.waitUntil(15_000) {
                compose.onAllNodes(androidx.compose.ui.test.hasText("Sort by date")).fetchSemanticsNodes().isNotEmpty()
            }
            shot("03-library-home")
            compose.onNodeWithText("Duplicates").performScrollTo().performClick()
            compose.waitUntil(10_000) {
                compose.onAllNodes(androidx.compose.ui.test.hasText("Plan duplicates")).fetchSemanticsNodes().isNotEmpty()
            }
            shot("04-duplicates")
            compose.onNodeWithText("Plan duplicates").assertIsDisplayed()

            fun back() {
                InstrumentationRegistry.getInstrumentation().uiAutomation
                    .performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
                Thread.sleep(300)
            }
            fun waitText(text: String, timeout: Long = 15_000) {
                compose.waitUntil(timeout) {
                    compose.onAllNodes(androidx.compose.ui.test.hasText(text, substring = true))
                        .fetchSemanticsNodes().isNotEmpty()
                }
            }
            back()
            waitText("Sort by date")
            compose.onNodeWithText("Review plan").performClick()
            waitText("Apply", 20_000)
            shot("05-plan-review")
            back()
            waitText("Sort by date")

            compose.onNodeWithText("Trash").performScrollTo().performClick()
            waitText("Trash is empty")
            shot("06-trash")
            back()
            waitText("Sort by date")

            compose.onNodeWithText("More ways to sort").performScrollTo().performClick()
            waitText("More ways to sort")
            shot("07-more-ways")
            compose.onNodeWithText("One by one").performScrollTo().performClick()
            waitText("Start One by one")
            shot("08-one-by-one")
        }
    }

    @Test
    fun settingsAndMaterializationSmoke() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val modelDir = ModelImporter.modelDir(context, ModelImporter.S2_ID)
        org.junit.Assume.assumeTrue("model not staged", modelDir.isDirectory)
        val root = File(context.filesDir, "ui-semantic-fixture").apply { deleteRecursively(); mkdirs() }
        val pictures = File(root, "Pictures").apply { mkdirs() }
        for ((name, color) in listOf("a.jpg" to Color.RED, "b.jpg" to Color.RED, "c.jpg" to Color.BLUE)) {
            val bmp = Bitmap.createBitmap(128, 128, Bitmap.Config.ARGB_8888)
            bmp.eraseColor(color)
            FileOutputStream(File(pictures, name)).use { bmp.compress(Bitmap.CompressFormat.JPEG, 90, it) }
        }
        val cache = File(context.cacheDir, "sift")
        val open = JSONObject(SiftNative.nativeOpen(JSONObject().put("version", 1).put("op", "library.init")
            .put("request_id", "ui-sem-init").put("payload", JSONObject().put("root", root.absolutePath)
                .put("cache_dir", cache.absolutePath).put("name", "UI semantic").put("time_zone", TimeZone.getDefault().id)).toString()))
        if (!open.optBoolean("ok")) throw AssertionError(open.toString())
        val handle = open.getJSONObject("result").getLong("handle")
        fun call(op: String): JSONObject {
            val r = JSONObject(SiftNative.nativeCall(handle, JSONObject().put("version", 1).put("op", op)
                .put("request_id", "ui-$op").put("payload", JSONObject()).toString()))
            if (!r.optBoolean("ok")) throw AssertionError("$op: $r")
            return r.getJSONObject("result")
        }
        call("semantic.index")
        call("semantic.groups")
        ModelConsentStore(context).recordAcceptance(MobileClip2Model.S2)
        context.getSharedPreferences("sift", 0).edit().putString("root", root.absolutePath).commit()
        ActivityScenario.launch(MainActivity::class.java).use {
            fun waitText(text: String, timeout: Long = 20_000) {
                compose.waitUntil(timeout) {
                    compose.onAllNodes(androidx.compose.ui.test.hasText(text, substring = true))
                        .fetchSemanticsNodes().isNotEmpty()
                }
            }
            waitText("Sort by date")
            compose.onNodeWithText("Settings").performClick()
            waitText("Visual model")
            shot("09-settings")
            compose.onNodeWithText("Smart groups").performScrollTo().performClick()
            waitText("Set up Smart groups")
            shot("10-model-setup")
            val consent = "I have read the license and understand this model is for Research Purposes only."
            if (compose.onAllNodes(androidx.compose.ui.test.hasText(consent)).fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithText(consent).performClick()
                compose.onNodeWithText("Accept and continue").performClick()
                Thread.sleep(300)
            }
            if (compose.onAllNodes(androidx.compose.ui.test.hasText("Enable Smart groups")).fetchSemanticsNodes().isNotEmpty()) {
                compose.onNodeWithText("Enable Smart groups").performScrollTo().performClick()
            }
            waitText("Index local photos")
            shot("11-smart-groups")
            compose.onAllNodesWithText("Copy into library")[0].performScrollTo().performClick()
            waitText("Review materialization plan", 20_000)
            shot("12-materialization-plan")
            compose.onAllNodesWithText("Apply", substring = true)[0].performClick()
            waitText("Done", 30_000)
            shot("13-materialization-result")
        }
    }
}
