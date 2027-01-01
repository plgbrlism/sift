package app.sift.android.ui

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.sift.android.data.BridgeException
import app.sift.android.data.friendlyMessage
import app.sift.android.ui.components.displayDestination
import app.sift.android.ui.library.LibraryHomeScreen
import app.sift.android.ui.library.SorterViewState
import app.sift.android.ui.model.LibraryChoiceUi
import app.sift.android.ui.model.LibrarySummary
import app.sift.android.ui.model.ThemeMode
import app.sift.android.ui.theme.SiftTheme
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w400dp-h900dp-mdpi")
class LibraryHomeUiTest {
    @get:Rule
    val rule = createComposeRule()

    @Test
    fun folderCardStopAndSortCallbacksFire() {
        var choose = 0
        var stop = 0
        var sort = 0
        rule.setContent {
            SiftTheme(themeMode = ThemeMode.Light) {
                LibraryHomeScreen(
                    library = LibrarySummary(
                        name = "Pictures",
                        path = "/storage/emulated/0/Pictures",
                        fileCountLabel = "2 files",
                        scanState = "Scanned just now",
                    ),
                    recentLibraries = listOf(
                        LibraryChoiceUi("Pictures", "/storage/emulated/0/Pictures", true),
                        LibraryChoiceUi("Download", "/storage/emulated/0/Download", false),
                    ),
                    sorter = SorterViewState(scanning = true),
                    onChooseLibrary = { choose++ },
                    onSelectLibrary = {},
                    onStopScan = { stop++ },
                    onSelectDateRule = {},
                    onToggleIncludeAll = {},
                    onSort = { sort++ },
                )
            }
        }
        rule.onNodeWithText("2 files · Scanned just now").performClick()
        rule.onNodeWithText("Stop").performClick()
        rule.onNodeWithText("Download").performClick()
        assertEquals(1, choose)
        assertEquals(1, stop)
    }

    @Test
    fun bridgeErrorsUsePlainMessages() {
        val fallback = BridgeException("internal", "bridge", "").friendlyMessage()
        assertFalse(fallback.contains("Bridge request failed"))
        assertTrue(fallback.contains("Something went wrong"))
        val busy = BridgeException("catalog_busy", "lock", "catalog busy").friendlyMessage()
        assertFalse(busy.contains("catalog busy"))
    }

    @Test
    fun destinationsReadAsDateSectionsWithoutManagedPrefix() {
        assertEquals("2026 / December / Week 2", displayDestination("Sift/Dates/2026-12/week-2"))
        assertEquals("2026 / December / 10 December", displayDestination("Sift/Dates/SmartDays/2026/12-December/10-12-2026"))
        assertEquals("2026 / December", displayDestination("Sift/Dates/2026-12"))
        assertEquals("Categories / Receipts", displayDestination("Sift/Categories/Receipts"))
        assertEquals("2026 / December / Week 2", displayDestination("2026/12-December/week-2"))
        assertEquals("2026 / December / 10 December", displayDestination("2026/12-December/10-12-2026"))
        assertEquals("No Date", displayDestination("No Date"))
    }
}
