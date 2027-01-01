package app.sift.android

import android.accessibilityservice.AccessibilityService
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.os.ParcelFileDescriptor
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.printToString
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.sift.android.data.SiftBridgeClient
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.io.FileOutputStream
import java.util.TimeZone

@RunWith(AndroidJUnit4::class)
class SorterFlowDeviceTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context: Context = instrumentation.targetContext

    private fun shell(command: String) {
        val fd = instrumentation.uiAutomation.executeShellCommand(command)
        ParcelFileDescriptor.AutoCloseInputStream(fd).use { it.readBytes() }
    }

    private fun grantRuntimeAccess() {
        shell("appops set ${context.packageName} MANAGE_EXTERNAL_STORAGE allow")
        shell("pm grant ${context.packageName} android.permission.POST_NOTIFICATIONS")
    }

    private fun writeImage(file: File, color: Int) {
        file.parentFile?.mkdirs()
        val bitmap = Bitmap.createBitmap(96, 96, Bitmap.Config.ARGB_8888)
        bitmap.eraseColor(color)
        FileOutputStream(file).use { bitmap.compress(Bitmap.CompressFormat.JPEG, 92, it) }
    }

    private fun newRoot(tag: String): File =
        File(context.filesDir, "sorter-flow-$tag-${System.nanoTime()}").apply {
            deleteRecursively()
            mkdirs()
        }

    private fun openAndScan(root: File, cacheDir: File): Pair<Long, String> {
        val payload = JSONObject()
            .put("root", root.absolutePath)
            .put("cache_dir", cacheDir.absolutePath)
            .put("name", root.name)
            .put("time_zone", TimeZone.getDefault().id)
        val opened = SiftBridgeClient.open("library.init", payload).getJSONObject("result")
        val handle = opened.getLong("handle")
        val libraryId = opened.getString("library_id")
        SiftBridgeClient.call(handle, "library.reconcile", JSONObject())
        val jobId = SiftBridgeClient.startJob(handle, "library.scan", JSONObject())
        val outcome = SiftBridgeClient.waitJob(handle, jobId)
        check(outcome.state == "succeeded") { "scan failed: ${outcome.error?.message}" }
        val files = outcome.result?.optInt("files") ?: -1
        check(files > 0) { "scan found $files files; result=${outcome.result}" }
        return handle to libraryId
    }

    private fun configurePrefs(root: File, configure: (android.content.SharedPreferences.Editor) -> Unit) {
        val editor = context.getSharedPreferences("sift", 0).edit().clear()
            .putString("root", root.absolutePath)
        configure(editor)
        editor.commit()
    }

    private fun waitForText(text: String, timeout: Long = 25_000) {
        compose.waitUntil(timeout) {
            compose.onAllNodes(hasText(text, substring = true)).fetchSemanticsNodes().isNotEmpty()
        }
    }

    private fun waitForTextGone(text: String, timeout: Long = 25_000) {
        compose.waitUntil(timeout) {
            compose.onAllNodes(hasText(text, substring = true)).fetchSemanticsNodes().isEmpty()
        }
    }

    private fun snapToText(text: String): androidx.compose.ui.test.SemanticsNodeInteraction {
        return compose.onNodeWithText(text).also { runCatching { it.performScrollTo() } }
    }

    private fun filesUnder(dir: File): List<File> =
        if (!dir.isDirectory) emptyList() else dir.walkTopDown().filter { it.isFile }.toList()

    private fun systemBack() {
        instrumentation.uiAutomation.performGlobalAction(AccessibilityService.GLOBAL_ACTION_BACK)
    }

    @Test
    fun exactDuplicatesApplyOnceAndUndoOnce() {
        grantRuntimeAccess()
        val root = newRoot("duplicates")
        val cacheDir = File(context.cacheDir, "sift")
        val pictures = File(root, "Pictures")
        val first = File(pictures, "a.jpg")
        writeImage(first, Color.RED)
        val second = File(pictures, "b.jpg")
        first.copyTo(second, overwrite = true)
        val (handle, _) = openAndScan(root, cacheDir)
        SiftBridgeClient.close(handle)
        configurePrefs(root) { editor ->
            editor.putString("sorter_kind_${root.absolutePath}", "date")
            editor.putString("date_rule_${root.absolutePath}", "year")
            editor.putBoolean("include_all_files_${root.absolutePath}", false)
        }
        try {
            ActivityScenario.launch(MainActivity::class.java).use {
                waitForText("Sort by", 60_000)
                compose.onNodeWithTag("sort-button").also { runCatching { it.performScrollTo() } }.performClick()
                waitForText("exact copies")
                waitForText("Apply")
                compose.onNodeWithText("Apply").performClick()
                waitForText("Apply plan")
                waitForText("Undo 2 moves")
                check(filesUnder(pictures).isEmpty()) { "both source files moved or trashed before undo" }
                check(filesUnder(File(root, "No Date")).size == 1) { "keeper did not move" }
                check(filesUnder(File(root, ".sift/Trash")).size == 1) { "exact copy did not reach Trash" }
                compose.onNodeWithText("Undo 2 moves").performClick()
                waitForText("Undid")
                check(first.isFile && second.isFile) { "Undo did not restore both files" }
            }
        } finally {
            root.deleteRecursively()
        }
    }

    @Test
    fun cleanEmptyFoldersRemovesOnlyEmptyDirectories() {
        grantRuntimeAccess()
        val root = newRoot("empty-folders")
        val pictures = File(root, "Pictures")
        val photo = File(pictures, "keep.jpg")
        writeImage(photo, Color.GREEN)
        File(root, "2026/01-January/22-01-2026").mkdirs()
        configurePrefs(root) { editor ->
            editor.putString("sorter_kind_${root.absolutePath}", "date")
        }
        try {
            ActivityScenario.launch(MainActivity::class.java).use {
                waitForText("Sort by", 60_000)
                compose.onNodeWithContentDescription("Misc").performClick()
                waitForText("Empty folders")
                compose.onNodeWithText("Empty folders").performClick()
                waitForText("Remove empty folders?")
                compose.onNodeWithText("Remove 3 folders").performClick()
                compose.waitUntil(15_000) { !File(root, "2026").exists() }
                check(photo.isFile) { "cleanup removed a file" }
                check(File(root, "Pictures").isDirectory) { "cleanup removed non-empty folder" }
            }
        } finally {
            root.deleteRecursively()
        }
    }
}
