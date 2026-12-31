@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.settings

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.model.ThemeMode
import app.sift.android.ui.theme.SiftPalette
import app.sift.android.ui.theme.SiftThemePreferences
import com.materialkolor.DynamicMaterialExpressiveTheme
import com.materialkolor.dynamiccolor.ColorSpec
import com.materialkolor.rememberDynamicMaterialThemeState

@Composable
fun SettingsScreen(
    library: String,
    path: String,
    onTrash: () -> Unit,
    onModelSetup: () -> Unit = {},
    onAbout: () -> Unit = {},
    themePreferences: SiftThemePreferences = SiftThemePreferences(),
    onThemePreferences: (SiftThemePreferences) -> Unit = {},
) {
    val isDark = MaterialTheme.colorScheme.surface.luminance() < 0.5f
    val paletteListState = rememberLazyListState(
        initialFirstVisibleItemIndex = SiftPalette.entries
            .indexOf(themePreferences.palette)
            .coerceAtLeast(0),
    )
    Column(Modifier.fillMaxSize()) {
        ScreenHeader(title = "Settings", subtitle = "sift 1.0.0")
        Column(
            modifier = Modifier
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            SectionTitle("Appearance")
            Surface(
                color = MaterialTheme.colorScheme.surfaceContainerLow,
                shape = MaterialTheme.shapes.large,
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text("Theme", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    Row(
                        modifier = Modifier
                            .horizontalScroll(rememberScrollState())
                            .selectableGroup(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        ThemeMode.entries.forEach { mode ->
                            FilterChip(
                                shapes = FilterChipDefaults.shapes(),
                                selected = themePreferences.mode == mode,
                                onClick = { onThemePreferences(themePreferences.copy(mode = mode)) },
                                label = { Text(mode.label) },
                            )
                        }
                    }
                    Text("Palette", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    LazyRow(
                        modifier = Modifier
                            .fillMaxWidth()
                            .selectableGroup(),
                        state = paletteListState,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        items(SiftPalette.entries, key = { it.name }) { palette ->
                            PaletteOption(
                                palette = palette,
                                selected = themePreferences.palette == palette,
                                isDark = isDark,
                                onClick = {
                                    onThemePreferences(themePreferences.copy(palette = palette))
                                },
                            )
                        }
                    }
                }
            }

            SectionTitle("Library")
            SettingsGroup {
                SettingsRow("Library", library)
                SettingsDivider()
                SettingsRow("Folder", path)
                SettingsDivider()
                SettingsRow("Trash", "Library tools Trash entry", onClick = onTrash)
            }

            SectionTitle("Model")
            SettingsGroup {
                SettingsRow("Visual model", "MobileCLIP2-S2 default. Import local files only.")
                SettingsDivider()
                SettingsRow("License notice", "Apple Machine Learning Research Model License. Research purposes only.")
                SettingsDivider()
                SettingsRow("Smart groups", "Model license, local import, and consent", onClick = onModelSetup)
            }

            SectionTitle("Storage and privacy")
            SettingsGroup {
                SettingsRow("Storage", "Primary shared storage")
                SettingsDivider()
                SettingsRow("Network", "No INTERNET permission. Sorting works offline.")
            }

            SectionTitle("About")
            SettingsGroup {
                SettingsRow("About", "Model notices and licenses", onClick = onAbout)
            }
        }
    }
}

@Composable
private fun SettingsGroup(content: @Composable () -> Unit) {
    Surface(
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        shape = MaterialTheme.shapes.large,
    ) {
        Column { content() }
    }
}

@Composable
private fun SettingsRow(
    title: String,
    detail: String,
    onClick: (() -> Unit)? = null,
) {
    val modifier = if (onClick != null) {
        Modifier
            .fillMaxWidth()
            .clickable(role = Role.Button, onClick = onClick)
            .padding(16.dp)
    } else {
        Modifier
            .fillMaxWidth()
            .padding(16.dp)
    }
    Column(modifier) {
        Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
        Text(detail, style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun SettingsDivider() {
    HorizontalDivider(
        modifier = Modifier.padding(horizontal = 16.dp),
        color = MaterialTheme.colorScheme.outlineVariant,
    )
}

@Composable
private fun SectionTitle(title: String) {
    Text(
        title,
        style = MaterialTheme.typography.titleLarge,
        fontWeight = FontWeight.SemiBold,
        modifier = Modifier.semantics { heading() },
    )
}

@Composable
private fun PaletteOption(
    palette: SiftPalette,
    selected: Boolean,
    isDark: Boolean,
    onClick: () -> Unit,
) {
    val state = rememberDynamicMaterialThemeState(
        seedColor = MaterialTheme.colorScheme.primary,
        isDark = isDark,
        isAmoled = false,
        specVersion = ColorSpec.SpecVersion.SPEC_2025,
        style = palette.style,
    )
    Surface(
        modifier = Modifier.selectable(
            selected = selected,
            onClick = onClick,
            role = Role.RadioButton,
        ),
        color = if (selected) {
            MaterialTheme.colorScheme.secondaryContainer
        } else {
            MaterialTheme.colorScheme.surfaceContainerHigh
        },
        shape = MaterialTheme.shapes.large,
        border = if (selected) BorderStroke(1.dp, MaterialTheme.colorScheme.primary) else null,
    ) {
        Column(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            DynamicMaterialExpressiveTheme(state = state, animate = false) {
                val scheme = MaterialTheme.colorScheme
                val colors = listOf(scheme.primary, scheme.secondary, scheme.tertiary, scheme.primaryContainer)
                Canvas(Modifier.size(44.dp)) {
                    val diameter = size.minDimension
                    colors.forEachIndexed { index, color ->
                        drawArc(
                            color = color,
                            startAngle = 180f + index * 90f,
                            sweepAngle = 90f,
                            useCenter = true,
                            topLeft = Offset((size.width - diameter) / 2f, (size.height - diameter) / 2f),
                            size = Size(diameter, diameter),
                        )
                    }
                }
            }
            Text(
                palette.label,
                style = MaterialTheme.typography.labelMedium,
                maxLines = 1,
            )
        }
    }
}

private val ThemeMode.label: String
    get() = when (this) {
        ThemeMode.System -> "System"
        ThemeMode.Light -> "Light"
        ThemeMode.Dark -> "Dark"
    }
