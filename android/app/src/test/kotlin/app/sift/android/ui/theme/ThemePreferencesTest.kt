package app.sift.android.ui.theme

import android.content.Context
import app.sift.android.ui.model.ThemeMode
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class ThemePreferencesTest {
    private val prefs = RuntimeEnvironment.getApplication()
        .getSharedPreferences("theme-test", Context.MODE_PRIVATE)

    @Test
    fun defaultsToSystemAndTonalSpot() {
        prefs.edit().clear().commit()

        assertEquals(
            SiftThemePreferences(mode = ThemeMode.System, palette = SiftPalette.TonalSpot),
            readThemePreferences(prefs),
        )
    }

    @Test
    fun roundTripsEveryThemeAndPalette() {
        ThemeMode.entries.forEach { mode ->
            SiftPalette.entries.forEach { palette ->
                val expected = SiftThemePreferences(mode = mode, palette = palette)
                writeThemePreferences(prefs, expected)
                assertEquals(expected, readThemePreferences(prefs))
            }
        }
    }

    @Test
    fun unknownStoredValuesFallBackToDefaults() {
        prefs.edit()
            .putString("theme_mode", "Sepia")
            .putString("palette_style", "Glitter")
            .commit()

        assertEquals(
            SiftThemePreferences(mode = ThemeMode.System, palette = SiftPalette.TonalSpot),
            readThemePreferences(prefs),
        )
    }

    @Test
    fun roundTripsCustomSeedColorAndDefaultsToSystem() {
        prefs.edit().clear().commit()
        assertEquals(null, readThemePreferences(prefs).seedColor)

        val expected = SiftThemePreferences(seedColor = 0xFF6750A4)
        writeThemePreferences(prefs, expected)
        assertEquals(expected, readThemePreferences(prefs))

        writeThemePreferences(prefs, SiftThemePreferences(seedColor = null))
        assertEquals(null, readThemePreferences(prefs).seedColor)
    }

    @Test
    fun paletteOptionsMapToDistinctMaterialKolorStyles() {
        assertEquals(7, SiftPalette.entries.map { it.style }.distinct().size)
    }
}
