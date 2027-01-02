package app.sift.android.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.sift.android.ui.history.HistoryScreen
import app.sift.android.ui.model.HistoryFilter
import app.sift.android.ui.model.HistoryOperationUi
import app.sift.android.ui.model.OperationStatus
import app.sift.android.ui.model.ThemeMode
import app.sift.android.ui.theme.SiftTheme
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w400dp-h900dp-mdpi")
class HistoryScreenUiTest {
    @get:Rule
    val rule = createComposeRule()

    @Test
    fun archiveMovesToArchivedAndUnarchiveReturnsToAll() {
        var archived by mutableStateOf(false)
        var filter by mutableStateOf(HistoryFilter.All)
        var unarchived = 0
        var deleted = 0
        var loadMore = 0
        val base = HistoryOperationUi(
            id = "op-1",
            type = "Date sort",
            countLabel = "2 files",
            timeLabel = "2027-01-01 10:00",
            status = OperationStatus.Done,
            archived = archived,
        )
        rule.setContent {
            SiftTheme(themeMode = ThemeMode.Light) {
                val visible = when (filter) {
                    HistoryFilter.All -> if (!archived) listOf(base) else emptyList()
                    HistoryFilter.Archived -> if (archived) listOf(base.copy(archived = true)) else emptyList()
                    else -> emptyList()
                }
                HistoryScreen(
                    operations = visible,
                    filter = filter,
                    onFilter = { filter = it },
                    onOpen = {},
                    onUndo = {},
                    onArchive = {
                        archived = true
                        filter = HistoryFilter.Archived
                    },
                    onUnarchive = {
                        unarchived++
                        archived = false
                        filter = HistoryFilter.All
                    },
                    onDeleteArchived = { deleted++ },
                    onLoadMore = { loadMore++ },
                    hasMore = filter == HistoryFilter.All,
                    onBack = null,
                )
            }
        }
        rule.onNodeWithText("Load more").performClick()
        assertEquals(1, loadMore)

        rule.onNodeWithContentDescription("More actions for Date sort").performClick()
        rule.waitForIdle()
        rule.onNodeWithText("Archive").assertIsDisplayed().performClick()
        rule.waitForIdle()
        assertEquals(HistoryFilter.Archived, filter)
        rule.onNodeWithText("Date sort").assertIsDisplayed()

        rule.onNodeWithText("Delete permanently").assertIsDisplayed()
        rule.onNodeWithText("Unarchive").assertIsDisplayed().performClick()
        rule.waitForIdle()
        assertEquals(1, unarchived)
        assertEquals(0, deleted)
        assertEquals(HistoryFilter.All, filter)
        rule.onNodeWithText("Date sort").assertIsDisplayed()
    }
}
