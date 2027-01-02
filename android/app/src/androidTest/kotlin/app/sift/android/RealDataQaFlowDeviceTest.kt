package app.sift.android

import android.content.Intent
import androidx.activity.ComponentActivity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.sift.android.data.NativeSiftRepository
import app.sift.android.ui.components.openWithIntent
import app.sift.android.ui.duplicates.DuplicateReviewScreen
import app.sift.android.ui.library.LibraryHomeScreen
import app.sift.android.ui.library.SorterViewState
import app.sift.android.ui.model.DuplicatePlanUi
import app.sift.android.ui.model.HistoryFilter
import app.sift.android.ui.model.LibrarySummary
import app.sift.android.ui.model.PlanCapabilities
import app.sift.android.ui.model.PlanItemsPageUi
import app.sift.android.ui.model.PlanSummaryUi
import app.sift.android.ui.model.ThemeMode
import app.sift.android.ui.plan.PlanReviewScreen
import app.sift.android.ui.theme.SiftTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

@RunWith(AndroidJUnit4::class)
class RealDataQaFlowDeviceTest {
    @get:Rule
    val rule = createAndroidComposeRule<ComponentActivity>()

    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val context = instrumentation.targetContext
    private val root = File("/sdcard/Pictures/Cleanup")
    private val takeout = File(root, "Takeout")

    private fun requireReal() {
        val args = InstrumentationRegistry.getArguments()
        assumeTrue("needs -e realdata 1", args.getString("realdata") == "1")
        assumeTrue("missing Takeout", takeout.isDirectory)
    }

    private fun openRepo(): NativeSiftRepository {
        val cache = File(context.cacheDir, "sift").absolutePath
        return NativeSiftRepository.chooseLibrary(root.absolutePath, cache, "Asia/Manila")
    }

    private fun makeDuplicateProbe(tag: String): Pair<File, List<File>> {
        val dir = File(takeout, "zz_qa_${tag}_${System.nanoTime()}")
        dir.mkdirs()
        val bytes = "sift qa duplicate $tag ${System.nanoTime()}".toByteArray()
        val a = File(dir, "a.jpg").apply { writeBytes(bytes) }
        val b = File(dir, "b.jpg").apply { writeBytes(bytes) }
        return dir to listOf(a, b)
    }

    @Test
    fun duplicateSelectAllReviewApplyTrashAndUndo() {
        requireReal()
        val (probeDir, files) = makeDuplicateProbe("dup")
        var repo: NativeSiftRepository? = null
        try {
            repo = openRepo()
            repo.reconcileAndScan()
            repo.planDuplicates()
            val groups = repo.duplicateGroups()
            val group = groups.firstOrNull { it.copies.any { copy -> copy.path.contains(probeDir.name) } }
            assertNotNull("probe duplicate group missing: ${groups.size} groups", group)
            val groupId = group!!.id
            var appliedClicks = 0

            rule.setContent {
                val currentRepo = repo!!
                var currentGroups by remember { mutableStateOf(groups) }
                var cleanSummary by remember { mutableStateOf<PlanSummaryUi?>(null) }
                SiftTheme(themeMode = ThemeMode.Light) {
                    val summary = cleanSummary
                    if (summary == null) {
                        DuplicateReviewScreen(
                            plan = DuplicatePlanUi(
                                planId = "qa",
                                exactGroups = currentGroups.size,
                                removeCount = currentGroups.sumOf { it.removeCount },
                            ),
                            groups = currentGroups,
                            onPlanDuplicates = {},
                            onBack = {},
                            onLoadMoreCopies = {},
                            onDecide = { _, _, _ -> },
                            onKeepAll = {},
                            onRemoveAllExact = { id ->
                                currentRepo.optimisticRemoveAll(id)
                                currentRepo.removeAllExactDuplicates(id)
                                currentGroups = currentRepo.duplicateGroups()
                            },
                            onReviewCleanPlan = {
                                cleanSummary = currentRepo.createCleanPlan()
                            },
                        )
                    } else {
                        PlanReviewScreen(
                            summary = summary,
                            groups = emptyList(),
                            capabilities = PlanCapabilities(),
                            expanded = false,
                            editMessage = null,
                            editError = null,
                            loadItemsPage = { _, _, _ -> PlanItemsPageUi(emptyList(), 0, null) },
                            onPreviewEdit = { summary },
                            onEdit = {},
                            onRefresh = {},
                            onBack = {},
                            onApply = { appliedClicks++ },
                        )
                    }
                }
            }

            rule.onNodeWithText("Select all copies for removal").performScrollTo().performClick()
            rule.waitForIdle()
            rule.onNodeWithText("1 copies selected for Trash.").assertIsDisplayed()
            rule.onNodeWithText("Review 1 copies").performClick()
            rule.waitForIdle()
            rule.onNodeWithText("Move 1 copies to Trash").assertIsDisplayed().assertIsEnabled().performClick()
            rule.waitForIdle()
            assertEquals(1, appliedClicks)

            val clean = repo.applyCleanPlan()
            assertEquals(1, clean.copiesMoved)
            assertTrue("keeper should remain", files.count { it.isFile } == 1)
            assertTrue("copy should be in Trash", repo.trashPage().items.any { it.name.startsWith("b.jpg") || it.name.startsWith("a.jpg") })

            val undo = repo.undoPlan(clean.operationId)
            assertTrue("undo should not be blocked", undo.blockers.isEmpty())
            repo.applyUndoPlan(undo)
            assertTrue("undo restores both probe files", files.all { it.isFile })
        } finally {
            repo?.close()
            probeDir.deleteRecursively()
        }
    }

    @Test
    fun archivedDeleteRemovesHistoryAndLinkedTrash() {
        requireReal()
        val (probeDir, files) = makeDuplicateProbe("archive")
        var repo: NativeSiftRepository? = null
        try {
            repo = openRepo()
            repo.reconcileAndScan()
            repo.planDuplicates()
            val group = repo.duplicateGroups().firstOrNull {
                it.copies.any { copy -> copy.path.contains(probeDir.name) }
            } ?: error("probe duplicate group missing")
            repo.optimisticRemoveAll(group.id)
            repo.removeAllExactDuplicates(group.id)
            val summary = repo.createCleanPlan()
            assertTrue(summary.duplicates.active)
            val clean = repo.applyCleanPlan()
            assertTrue(clean.copiesMoved == 1)
            val opId = clean.operationId
            repo.archiveOperation(opId)
            val preview = repo.archivedDeletePreview(opId)
            assertTrue("linked trash expected", preview.trashCount >= 1)
            val trashBefore = repo.trashPage().totalCount
            val deleted = repo.deleteArchivedOperation(opId)
            assertEquals(preview.trashCount, deleted.trashCount)
            assertNull("deleted history entry should be hidden", repo.operation(opId))
            assertEquals(trashBefore - preview.trashCount, repo.trashPage().totalCount)
            assertFalse(
                "deleted operation should not be in archived history",
                repo.historyPage(HistoryFilter.Archived, 0, 50).operations.any { it.id == opId },
            )
            assertTrue("keeper remains", files.count { it.isFile } == 1)
            assertTrue("linked trash media was permanently removed", !File(root, ".sift/Trash").walkTopDown().any {
                it.isFile && it.name.contains(probeDir.name)
            })
        } finally {
            repo?.close()
            probeDir.deleteRecursively()
        }
    }

    @Test
    fun pullDownOnSortTriggersRescan() {
        var rescans = 0
        rule.setContent {
            SiftTheme(themeMode = ThemeMode.Light) {
                LibraryHomeScreen(
                    library = LibrarySummary(
                        name = "Cleanup",
                        path = root.absolutePath,
                        fileCountLabel = "23,685 files",
                        scanState = "Scanned just now",
                    ),
                    recentLibraries = emptyList(),
                    sorter = SorterViewState(scanning = false),
                    onChooseLibrary = {},
                    onSelectLibrary = {},
                    onStopScan = {},
                    onRescan = { rescans++ },
                    onSelectDateRule = {},
                    onToggleIncludeAll = {},
                    onSort = {},
                )
            }
        }
        rule.onNodeWithTag("sort-home-scroll").performTouchInput {
            swipeDown(startY = top + 100f, endY = bottom - 100f, durationMillis = 350)
        }
        rule.waitForIdle()
        assertEquals(1, rescans)
    }

    @Test
    fun openWithBuildsGrantedContentChooserAndLaunches() {
        requireReal()
        val file = File(takeout, "Google Photos/Photos from 2000/dacumos paul gabriel m (5).jpg")
        assertTrue("sample photo missing", file.isFile)
        val chooser = openWithIntent(context, file)
        assertEquals(Intent.ACTION_CHOOSER, chooser.action)
        @Suppress("DEPRECATION")
        val target = chooser.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
        assertNotNull(target)
        assertEquals(Intent.ACTION_VIEW, target!!.action)
        assertEquals("content", target.data?.scheme)
        assertEquals("image/jpeg", target.type)
        assertTrue(target.flags and Intent.FLAG_GRANT_READ_URI_PERMISSION != 0)
        rule.activity.startActivity(chooser)
        Thread.sleep(700)
        instrumentation.uiAutomation.performGlobalAction(android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK)
    }
}
