@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp

private val seedPresets = listOf(
    0xFF006874, 0xFF006A6A, 0xFF2E6C3F, 0xFF7D5700,
    0xFF9A4600, 0xFFB3261E, 0xFF8E4585, 0xFF6750A4,
    0xFF3F5F90, 0xFF00658F,
).map { Color(it) }

@Composable
fun SeedColorDialog(
    current: Long?,
    onSelect: (Long?) -> Unit,
    onDismiss: () -> Unit,
) {
    val initial = current?.let { Color(it) }
    var hue by remember { mutableFloatStateOf(initial?.let { colorHue(it) } ?: 0.55f) }
    var saturation by remember { mutableFloatStateOf(initial?.let { colorSaturation(it) } ?: 0.55f) }
    var lightness by remember { mutableFloatStateOf(initial?.let { colorLightness(it) } ?: 0.45f) }
    val preview = Color.hsl(hue * 360f, saturation, lightness)

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Color") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Box(
                    modifier = Modifier
                        .align(Alignment.CenterHorizontally)
                        .size(72.dp)
                        .clip(CircleShape)
                        .background(preview),
                )
                Text("System", style = MaterialTheme.typography.labelLarge)
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Surface(
                        color = if (current == null) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surfaceContainerHigh,
                        contentColor = if (current == null) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurface,
                        shape = CircleShape,
                        modifier = Modifier.clickable { onSelect(null) },
                    ) {
                        Text("Use system", modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp), style = MaterialTheme.typography.labelMedium)
                    }
                    Text(
                        if (current == null) "Matches wallpaper" else "Custom",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    seedPresets.forEach { color ->
                        Box(
                            modifier = Modifier
                                .size(28.dp)
                                .clip(CircleShape)
                                .background(color)
                                .clickable {
                                    hue = colorHue(color)
                                    saturation = colorSaturation(color)
                                    lightness = colorLightness(color)
                                },
                        )
                    }
                }
                Text("Hue", style = MaterialTheme.typography.labelMedium)
                Slider(value = hue, onValueChange = { hue = it })
                Text("Saturation", style = MaterialTheme.typography.labelMedium)
                Slider(value = saturation, onValueChange = { saturation = it })
                Text("Brightness", style = MaterialTheme.typography.labelMedium)
                Slider(value = lightness, onValueChange = { lightness = it })
            }
        },
        confirmButton = {
            TextButton(
                shapes = ButtonDefaults.shapes(),
                onClick = { onSelect(preview.toArgb().toLong()) },
            ) { Text("Custom") }
        },
        dismissButton = {
            TextButton(shapes = ButtonDefaults.shapes(), onClick = onDismiss) { Text("Cancel") }
        },
    )
}

private fun colorHsv(color: Color): FloatArray =
    FloatArray(3).also { android.graphics.Color.colorToHSV(color.toArgb(), it) }

private fun colorHue(color: Color): Float = colorHsv(color)[0] / 360f
private fun colorSaturation(color: Color): Float = colorHsv(color)[1]
private fun colorLightness(color: Color): Float = colorHsv(color)[2]
