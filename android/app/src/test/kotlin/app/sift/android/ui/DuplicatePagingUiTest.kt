package app.sift.android.ui

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.onNodeWithTag
import app.sift.android.ui.duplicates.DuplicateReviewScreen
import app.sift.android.ui.model.DuplicateCopyUi
import app.sift.android.ui.model.DuplicateGroupUi
import app.sift.android.ui.model.DuplicatePlanUi
import app.sift.android.ui.model.ReviewState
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
class DuplicatePagingUiTest {
    @get:Rule
    val rule = createComposeRule()

    @Test
    fun loadMoreCopiesAndGroupsButtonsInvokeCallbacks() {
        var moreCopies = 0
        var moreGroups = 0
        val keeper = DuplicateCopyUi(
            id = "a",
            name = "a.jpg",
            path = "Pictures/a.jpg",
            sizeBytes = 10,
            state = ReviewState.Keep,
            effective = ReviewState.Keep,
            isKeeper = true,
        )
        val loaded = DuplicateCopyUi(
            id = "b",
            name = "b.jpg",
            path = "Pictures/b.jpg",
            sizeBytes = 10,
        )
        val group = DuplicateGroupUi(
            id = "g1",
            keeper = keeper,
            copies = listOf(loaded),
            copyCount = 3,
            loadedCount = 1,
            keepCount = 0,
            removeCount = 0,
        )
        rule.setContent {
            SiftTheme(themeMode = ThemeMode.Light) {
                DuplicateReviewScreen(
                    plan = DuplicatePlanUi("p1", 1, 0),
                    groups = listOf(group),
                    onPlanDuplicates = {},
                    onBack = {},
                    hasMoreGroups = true,
                    onLoadMoreGroups = { moreGroups++ },
                    onLoadMoreCopies = { moreCopies++ },
                    onDecide = { _, _, _ -> },
                    onKeepAll = {},
                    onRemoveAllExact = {},
                    onReviewCleanPlan = {},
                )
            }
        }
        rule.onNodeWithText("Show more copies (1 of 3)").performScrollTo().performClick()
        assertEquals(1, moreCopies)
        rule.onNodeWithTag("duplicate-review-list").performScrollToNode(hasText("Load more groups"))
        rule.onNodeWithText("Load more groups").performClick()
        assertEquals(1, moreGroups)
    }
}
