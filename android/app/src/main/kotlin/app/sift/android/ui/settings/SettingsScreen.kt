@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.settings

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Label
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.PillGroup
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.pressScale
import app.sift.android.ui.model.ThemeMode
import app.sift.android.ui.theme.SiftPalette
import app.sift.android.ui.theme.SiftThemePreferences

@Composable
fun SettingsScreen(
    library: String,
    path: String,
    onAbout: () -> Unit = {},
    themePreferences: SiftThemePreferences = SiftThemePreferences(),
    onThemePreferences: (SiftThemePreferences) -> Unit = {},
    onBack: (() -> Unit)? = null,
) {
    val isDark = MaterialTheme.colorScheme.surface.luminance() < 0.5f
    var showSeedPicker by remember { mutableStateOf(false) }
    if (showSeedPicker) {
        SeedColorDialog(
            current = themePreferences.seedColor,
            onSelect = { seed ->
                onThemePreferences(themePreferences.copy(seedColor = seed))
                showSeedPicker = false
            },
            onDismiss = { showSeedPicker = false },
        )
    }
    val paletteListState = rememberLazyListState(
        initialFirstVisibleItemIndex = SiftPalette.entries
            .indexOf(themePreferences.palette)
            .coerceAtLeast(0),
    )
    Column(Modifier.fillMaxSize()) {
        ScreenHeader(title = "Settings", subtitle = "sift 1.0.0", onBack = onBack)
        Column(
            modifier = Modifier
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            SectionTitle("Appearance")
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text("Theme", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                PillGroup(
                    options = ThemeMode.entries,
                    selected = themePreferences.mode,
                    onSelect = { mode -> onThemePreferences(themePreferences.copy(mode = mode)) },
                ) { mode, _ ->
                    Text(mode.label)
                }
            }

            ColorSwatchRow(
                seedColor = themePreferences.seedColor,
                onClick = { showSeedPicker = true },
            )

            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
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

            SectionTitle("Library")
            SettingsSegmentedGroup(
                listOf(
                    SettingsRowData("Library", library, icon = Icons.Rounded.Folder),
                    SettingsRowData("Folder", path, icon = Icons.Rounded.Folder),
                ),
            )

            SectionTitle("Storage and privacy")
            SettingsSegmentedGroup(
                listOf(
                    SettingsRowData("Storage", "Primary shared storage", icon = Icons.Rounded.Folder),
                    SettingsRowData("Network", "No INTERNET permission. Sorting works offline.", icon = Icons.Rounded.Lock),
                ),
            )

            SectionTitle("About")
            SettingsSegmentedGroup(
                listOf(
                    SettingsRowData("About", "Offline sorting and cleanup", icon = Icons.Rounded.Info, onClick = onAbout),
                ),
            )
        }
    }
}

@Composable
private fun ColorSwatchRow(
    seedColor: Long?,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .pressScale(interaction, pressedScale = 0.98f)
            .clickable(
                interactionSource = interaction,
                indication = null,
                role = Role.Button,
                onClick = onClick,
            )
            .padding(vertical = 4.dp, horizontal = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Surface(
            modifier = Modifier.size(44.dp),
            shape = androidx.compose.foundation.shape.CircleShape,
            color = seedColor?.let { androidx.compose.ui.graphics.Color(it) }
                ?: MaterialTheme.colorScheme.primary,
            border = BorderStroke(2.dp, MaterialTheme.colorScheme.outlineVariant),
        ) {}
        Text(
            if (seedColor == null) "System" else "Custom",
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.SemiBold,
        )
    }
}

private data class SettingsRowData(
    val title: String,
    val detail: String,
    val icon: ImageVector? = null,
    val onClick: (() -> Unit)? = null,
)

private fun segmentShape(index: Int, count: Int): androidx.compose.ui.graphics.Shape {
    val outer = 24.dp
    val inner = 6.dp
    val top = if (index == 0) outer else inner
    val bottom = if (index == count - 1) outer else inner
    return androidx.compose.foundation.shape.RoundedCornerShape(
        topStart = top,
        topEnd = top,
        bottomStart = bottom,
        bottomEnd = bottom,
    )
}

@Composable
private fun SettingsSegmentedGroup(rows: List<SettingsRowData>) {
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        rows.forEachIndexed { index, row ->
            SettingsRow(row, segmentShape(index, rows.size))
        }
    }
}

@Composable
private fun SettingsRow(
    row: SettingsRowData,
    shape: androidx.compose.ui.graphics.Shape,
) {
    val interaction = remember { MutableInteractionSource() }
    val modifier = if (row.onClick != null) {
        Modifier
            .fillMaxWidth()
            .pressScale(interaction, pressedScale = 0.98f)
            .clickable(
                interactionSource = interaction,
                indication = null,
                role = Role.Button,
                onClick = row.onClick,
            )
            .padding(16.dp)
    } else {
        Modifier
            .fillMaxWidth()
            .padding(16.dp)
    }
    Surface(
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        shape = shape,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = modifier,
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (row.icon != null) {
                Icon(row.icon, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
            }
            Column(Modifier.weight(1f)) {
                Text(row.title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                Text(row.detail, style = MaterialTheme.typography.bodySmall)
            }
        }
    }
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

private fun previewPaletteColors(palette: SiftPalette, seed: Color, isDark: Boolean): List<Color> {
    val hsv = FloatArray(3)
    android.graphics.Color.colorToHSV(seed.toArgb(), hsv)
    val h = hsv[0]
    val s = hsv[1].coerceAtLeast(0.2f)
    val v = if (isDark) 0.78f else 0.55f
    fun c(hue: Float, sat: Float, value: Float = v): Color =
        Color(android.graphics.Color.HSVToColor(floatArrayOf((hue % 360f + 360f) % 360f, sat.coerceIn(0f, 1f), value.coerceIn(0f, 1f))))
    return when (palette) {
        SiftPalette.TonalSpot -> listOf(c(h, s * 0.55f), c(h + 15f, s * 0.35f), c(h + 55f, s * 0.5f), c(h, s * 0.35f, v + 0.25f))
        SiftPalette.Expressive -> listOf(c(h, s * 0.9f), c(h + 35f, s * 0.8f), c(h + 110f, s * 0.85f), c(h, s * 0.55f, v + 0.25f))
        SiftPalette.Vibrant -> listOf(c(h, s), c(h + 25f, s), c(h + 65f, s), c(h, s * 0.8f, v + 0.25f))
        SiftPalette.Fidelity -> listOf(seed, c(h + 12f, s * 0.85f), c(h - 20f, s * 0.75f), c(h, s * 0.4f, v + 0.25f))
        SiftPalette.Neutral -> listOf(c(h, s * 0.12f), c(h + 10f, s * 0.08f), c(h - 10f, s * 0.1f), c(h, s * 0.06f, v + 0.25f))
        SiftPalette.Monochrome -> listOf(c(0f, 0f, v), c(0f, 0f, v * 0.75f), c(0f, 0f, v * 1.15f), c(0f, 0f, v + 0.25f))
        SiftPalette.FruitSalad -> listOf(c(h, s), c(h + 120f, s), c(h + 240f, s), c(h + 60f, s * 0.8f, v + 0.2f))
    }
}

@Composable
private fun PaletteOption(
    palette: SiftPalette,
    selected: Boolean,
    isDark: Boolean,
    onClick: () -> Unit,
) {
    val colors = previewPaletteColors(palette, MaterialTheme.colorScheme.primary, isDark)
    Column(
        modifier = Modifier
            .selectable(
                selected = selected,
                onClick = onClick,
                role = Role.RadioButton,
            )
            .padding(horizontal = 4.dp, vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(
            modifier = Modifier
                .size(56.dp)
                .then(
                    if (selected) {
                        Modifier.border(2.dp, MaterialTheme.colorScheme.primary, CircleShape)
                    } else {
                        Modifier
                    }
                )
                .padding(6.dp),
        ) {
            Canvas(Modifier.fillMaxSize()) {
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
            color = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            maxLines = 1,
        )
    }
}

private val ThemeMode.label: String
    get() = when (this) {
        ThemeMode.System -> "System"
        ThemeMode.Light -> "Light"
        ThemeMode.Dark -> "Dark"
    }
