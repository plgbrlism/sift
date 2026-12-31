package app.sift.android.ui.theme

import android.content.SharedPreferences
import androidx.core.content.edit
import app.sift.android.ui.model.ThemeMode
import com.materialkolor.PaletteStyle

enum class SiftPalette(val label: String, val style: PaletteStyle) {
    TonalSpot("Tonal spot", PaletteStyle.TonalSpot),
    Expressive("Expressive", PaletteStyle.Expressive),
    Vibrant("Vibrant", PaletteStyle.Vibrant),
    Fidelity("Fidelity", PaletteStyle.Fidelity),
    Neutral("Neutral", PaletteStyle.Neutral),
    Monochrome("Monochrome", PaletteStyle.Monochrome),
    FruitSalad("Fruit salad", PaletteStyle.FruitSalad),
}

data class SiftThemePreferences(
    val mode: ThemeMode = ThemeMode.System,
    val palette: SiftPalette = SiftPalette.Fidelity,
)

fun readThemePreferences(prefs: SharedPreferences): SiftThemePreferences {
    val mode = prefs.getString(KEY_THEME_MODE, null)
        ?.let { saved -> ThemeMode.entries.firstOrNull { it.name == saved } }
        ?: ThemeMode.System
    val palette = prefs.getString(KEY_PALETTE, null)
        ?.let { saved -> SiftPalette.entries.firstOrNull { it.name == saved } }
        ?: SiftPalette.Fidelity
    return SiftThemePreferences(mode = mode, palette = palette)
}

fun writeThemePreferences(prefs: SharedPreferences, preferences: SiftThemePreferences) {
    prefs.edit {
        putString(KEY_THEME_MODE, preferences.mode.name)
        putString(KEY_PALETTE, preferences.palette.name)
    }
}

private const val KEY_THEME_MODE = "theme_mode"
private const val KEY_PALETTE = "palette_style"
