package app.sift.android.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import app.sift.android.ui.model.ThemeMode
import app.sift.android.ui.settings.SettingsScreen
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.math.max
import kotlin.math.min

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w400dp-h900dp-mdpi")
class ThemeUiTest {
    @get:Rule
    val rule = createComposeRule()

    @Test
    fun palettesGenerateDistinctSchemesWithReadableMainRoles() {
        var palette by mutableStateOf(SiftPalette.TonalSpot)
        var colors by mutableStateOf<ThemeColors?>(null)

        rule.setContent {
            SiftTheme(themeMode = ThemeMode.Light, palette = palette) {
                val scheme = MaterialTheme.colorScheme
                colors = ThemeColors(
                    primary = scheme.primary,
                    onPrimary = scheme.onPrimary,
                    surface = scheme.surface,
                    onSurface = scheme.onSurface,
                    secondaryContainer = scheme.secondaryContainer,
                    onSecondaryContainer = scheme.onSecondaryContainer,
                )
            }
        }

        val seenPrimaries = mutableSetOf<Color>()
        SiftPalette.entries.forEach { option ->
            rule.runOnIdle { palette = option }
            rule.waitForIdle()
            val scheme = requireNotNull(colors)
            seenPrimaries += scheme.primary
            assertTrue("${option.label} primary contrast", contrast(scheme.primary, scheme.onPrimary) >= 4.5f)
            assertTrue("${option.label} surface contrast", contrast(scheme.surface, scheme.onSurface) >= 4.5f)
            assertTrue(
                "${option.label} secondary container contrast",
                contrast(scheme.secondaryContainer, scheme.onSecondaryContainer) >= 4.5f,
            )
        }
        assertEquals(SiftPalette.entries.size, seenPrimaries.size)
    }

    @Test
    fun settingsExposesAppearanceChoicesAndUpdatesThemeMode() {
        var preferences by mutableStateOf(SiftThemePreferences())
        rule.setContent {
            SiftTheme(themeMode = ThemeMode.Light, palette = preferences.palette) {
                SettingsScreen(
                    library = "Phone photos",
                    path = "/storage/emulated/0/Pictures",
                    onTrash = {},
                    themePreferences = preferences,
                    onThemePreferences = { preferences = it },
                )
            }
        }

        rule.onNodeWithText("Appearance").assertExists()
        rule.onNodeWithText("Fidelity").assertExists()
        rule.onNodeWithText("Dark").performClick()
        rule.waitForIdle()

        assertEquals(ThemeMode.Dark, preferences.mode)
        assertEquals(SiftPalette.Fidelity, preferences.palette)
    }

    private data class ThemeColors(
        val primary: Color,
        val onPrimary: Color,
        val surface: Color,
        val onSurface: Color,
        val secondaryContainer: Color,
        val onSecondaryContainer: Color,
    )

    private fun contrast(a: Color, b: Color): Float {
        val bright = max(a.luminance(), b.luminance()) + 0.05f
        val dark = min(a.luminance(), b.luminance()) + 0.05f
        return bright / dark
    }
}
