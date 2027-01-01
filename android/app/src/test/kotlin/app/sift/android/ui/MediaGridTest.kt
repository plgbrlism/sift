package app.sift.android.ui

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.performClick
import app.sift.android.ui.components.MediaGrid
import app.sift.android.ui.model.PlanAction
import app.sift.android.ui.model.PlanItemUi
import app.sift.android.ui.model.ThemeMode
import app.sift.android.ui.theme.SiftTheme
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w400dp-h900dp-mdpi")
class MediaGridTest {
    @get:Rule
    val rule = createComposeRule()

    @Test
    fun gridHidesNamesAndOpensPreviewOnlyOnTap() {
        val item = PlanItemUi(
            id = "one",
            name = "photo.jpg",
            currentFolder = "Pictures",
            newFolder = "2026",
            capture = "2026-12-09",
            action = PlanAction.Move,
            sourcePath = "Pictures/photo.jpg",
            kind = "other",
            extension = "pdf",
        )
        rule.setContent {
            SiftTheme(themeMode = ThemeMode.Light) {
                MediaGrid(
                    items = listOf(item),
                    libraryRoot = "/tmp",
                    editMode = true,
                    onRequestEdit = {},
                )
            }
        }
        rule.onNodeWithText("photo.jpg").assertDoesNotExist()
        rule.onNodeWithText("PDF").assertIsDisplayed()
        rule.onNodeWithTag("media-tile-one").performClick()
        rule.waitForIdle()
        rule.onAllNodesWithText("photo.jpg").onFirst().assertIsDisplayed()
        rule.onNodeWithText("Exclude").assertIsDisplayed()
    }
}
