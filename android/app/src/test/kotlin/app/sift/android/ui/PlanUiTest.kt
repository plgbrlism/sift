package app.sift.android.ui

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.performClick
import app.sift.android.ui.model.DuplicateSummaryUi
import app.sift.android.ui.model.PlanCapabilities
import app.sift.android.ui.model.PlanKindUi
import app.sift.android.ui.model.PlanSummaryUi
import app.sift.android.ui.plan.PlanReviewScreen
import app.sift.android.ui.theme.SiftTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w400dp-h900dp-mdpi")
class PlanUiTest {
    @get:Rule
    val rule = createComposeRule()

    private fun summary(stale: Boolean, moves: Int) = PlanSummaryUi(
        id = "p-1",
        title = "Review plan",
        subtitle = "$moves files will move into 2 folders.",
        moveCount = moves,
        inPlaceCount = 0,
        skippedCount = 0,
        excludedCount = 0,
        blockedCount = 0,
        warnings = emptyList(),
        stale = stale,
        createdLabel = "2026-12-31T10:00:00Z",
        libraryName = "Phone photos",
    )

    @Test
    fun stalePlanShowsRefreshAndNoApply() {
        rule.setContent {
            SiftTheme(themeMode = app.sift.android.ui.model.ThemeMode.Light) {
                PlanReviewScreen(
                    summary = summary(stale = true, moves = 3),
                    groups = emptyList(),
                    capabilities = PlanCapabilities(),
                    expanded = false,
                    editMessage = null,
                    editError = null,
                    loadItemsPage = { _, _, _ -> app.sift.android.ui.model.PlanItemsPageUi(emptyList(), 0, null) },
                    onPreviewEdit = { summary(stale = false, moves = 3) },
                    onEdit = {},
                    onRefresh = {},
                    onBack = {},
                    onApply = {},
                )
            }
        }
        rule.onNodeWithText("Files changed since this plan. Refresh the plan.").assertIsDisplayed()
        rule.onNodeWithText("Refresh plan").assertIsDisplayed()
        rule.onNodeWithText("Apply").assertDoesNotExist()
    }

    @Test
    fun cleanPlanWithZeroFolderMovesEnablesApplyFromCleanCopies() {
        var applied = 0
        val clean = summary(stale = false, moves = 0).copy(
            kind = PlanKindUi.Clean,
            duplicates = DuplicateSummaryUi(active = true, groups = 1, copies = 2),
        )
        rule.setContent {
            SiftTheme(themeMode = app.sift.android.ui.model.ThemeMode.Light) {
                PlanReviewScreen(
                    summary = clean,
                    groups = emptyList(),
                    capabilities = PlanCapabilities(),
                    expanded = false,
                    editMessage = null,
                    editError = null,
                    loadItemsPage = { _, _, _ -> app.sift.android.ui.model.PlanItemsPageUi(emptyList(), 0, null) },
                    onPreviewEdit = { clean },
                    onEdit = {},
                    onRefresh = {},
                    onBack = {},
                    onApply = { applied++ },
                )
            }
        }
        rule.onNodeWithText("Move 2 copies to Trash").assertIsDisplayed().assertIsEnabled().performClick()
        rule.waitForIdle()
        org.junit.Assert.assertEquals(1, applied)
    }

    @Test
    @Config(qualifiers = "w400dp-h900dp-mdpi", fontScale = 2.0f)
    fun zeroMovesDisablesApplyAtLargeText() {
        rule.setContent {
            SiftTheme(themeMode = app.sift.android.ui.model.ThemeMode.Light) {
                PlanReviewScreen(
                    summary = summary(stale = false, moves = 0),
                    groups = emptyList(),
                    capabilities = PlanCapabilities(),
                    expanded = false,
                    editMessage = null,
                    editError = null,
                    loadItemsPage = { _, _, _ -> app.sift.android.ui.model.PlanItemsPageUi(emptyList(), 0, null) },
                    onPreviewEdit = { summary(stale = false, moves = 0) },
                    onEdit = {},
                    onRefresh = {},
                    onBack = {},
                    onApply = {},
                )
            }
        }
        rule.onAllNodesWithText("Nothing to move").onFirst().assertIsDisplayed()
        rule.onNodeWithText("Apply").assertDoesNotExist()
    }
}
