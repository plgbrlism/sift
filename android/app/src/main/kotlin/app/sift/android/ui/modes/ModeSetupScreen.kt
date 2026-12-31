@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.modes

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.StickyActionBar
import app.sift.android.ui.model.AnyFilesScheme
import app.sift.android.ui.model.FileTimeSource
import app.sift.android.ui.model.ModeOptions
import app.sift.android.ui.model.ModeRequest
import app.sift.android.ui.model.SortMode

@Composable
fun ModeSetupScreen(
    mode: SortMode,
    onBack: () -> Unit,
    onCreatePlan: (ModeRequest) -> Unit,
) {
    when (mode) {
        SortMode.Events -> EventsSetup(onBack = onBack, onCreatePlan = onCreatePlan)
        SortMode.DateAllFiles -> DateAllFilesSetup(onBack = onBack, onCreatePlan = onCreatePlan)
        else -> SimpleModeSetup(mode = mode, onBack = onBack, onCreatePlan = onCreatePlan)
    }
}

@Composable
private fun EventsSetup(
    onBack: () -> Unit,
    onCreatePlan: (ModeRequest) -> Unit,
) {
    var gapText by remember { mutableStateOf("6") }
    var minText by remember { mutableStateOf("10") }
    val gap = gapText.toIntOrNull()
    val minFiles = minText.toIntOrNull()
    val gapValid = gap != null && gap in 1..168
    val minValid = minFiles != null && minFiles in 2..1000
    val valid = gapValid && minValid

    Scaffold(
        topBar = {
            ScreenHeader(
                title = "Events",
                subtitle = "Groups photos by time gaps.",
                onBack = onBack,
            )
        },
        bottomBar = {
            StickyActionBar {
                Button(
                    shapes = ButtonDefaults.shapes(),
                    onClick = {
                        if (gap != null && minFiles != null) {
                            onCreatePlan(ModeRequest(SortMode.Events, ModeOptions.Events(gap, minFiles)))
                        }
                    },
                    enabled = valid,
                    modifier = Modifier.fillMaxWidth(),
                ) { Text("Review plan") }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(
                "A new event starts when photos are further apart than the gap. Short runs stay in place.",
                style = MaterialTheme.typography.bodyLarge,
            )
            OutlinedTextField(
                value = gapText,
                onValueChange = { gapText = it.filter(Char::isDigit).take(3) },
                label = { Text("Gap in hours") },
                supportingText = {
                    Text(
                        if (gapValid) "1 to 168 hours. Default 6."
                        else "Gap must be 1 to 168 hours.",
                    )
                },
                isError = !gapValid,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            OutlinedTextField(
                value = minText,
                onValueChange = { minText = it.filter(Char::isDigit).take(4) },
                label = { Text("Minimum files per event") },
                supportingText = {
                    Text(
                        if (minValid) "2 to 1000 files. Default 10."
                        else "Minimum must be 2 to 1000 files.",
                    )
                },
                isError = !minValid,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            Text(
                "Nothing moves before you review the plan and tap Apply. You can rename, merge, split, or skip events before applying.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun DateAllFilesSetup(
    onBack: () -> Unit,
    onCreatePlan: (ModeRequest) -> Unit,
) {
    var source by remember { mutableStateOf(FileTimeSource.Modified) }
    var scheme by remember { mutableStateOf(AnyFilesScheme.WeekOfMonth) }

    Scaffold(
        topBar = {
            ScreenHeader(
                title = "Date, all files",
                subtitle = "Media uses capture date. Other files use file time.",
                onBack = onBack,
            )
        },
        bottomBar = {
            StickyActionBar {
                Button(
                    shapes = ButtonDefaults.shapes(),
                    onClick = {
                        onCreatePlan(
                            ModeRequest(
                                SortMode.DateAllFiles,
                                ModeOptions.DateAllFiles(fileTimeSource = source, scheme = scheme),
                            ),
                        )
                    },
                    modifier = Modifier.fillMaxWidth(),
                ) { Text("Review plan") }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(
                "File time source for non-media files",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.semantics { heading() },
            )
            Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                FileTimeSource.entries.forEach { option ->
                    val selected = source == option
                    Surface(
                        modifier = Modifier
                            .fillMaxWidth()
                            .selectable(
                                selected = selected,
                                onClick = { source = option },
                                role = Role.RadioButton,
                            ),
                        color = if (selected) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.surfaceVariant,
                        shape = MaterialTheme.shapes.medium,
                    ) {
                        Row(Modifier.padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                            RadioButton(selected = selected, onClick = null)
                            Text(option.label, Modifier.padding(start = 12.dp), style = MaterialTheme.typography.bodyLarge)
                        }
                    }
                }
            }
            Text(
                "Folder scheme",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.semantics { heading() },
            )
            Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                AnyFilesScheme.entries.forEach { option ->
                    val selected = scheme == option
                    Surface(
                        modifier = Modifier
                            .fillMaxWidth()
                            .selectable(
                                selected = selected,
                                onClick = { scheme = option },
                                role = Role.RadioButton,
                            ),
                        color = if (selected) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceVariant,
                        shape = MaterialTheme.shapes.medium,
                    ) {
                        Row(Modifier.padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                            RadioButton(selected = selected, onClick = null)
                            Column(Modifier.padding(start = 12.dp)) {
                                Text(option.label, style = MaterialTheme.typography.bodyLarge)
                                Text(
                                    "Goes to ${option.example}",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
            }
            Text(
                "Busy days counts all files. Day names are not offered for Date, all files.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun SimpleModeSetup(
    mode: SortMode,
    onBack: () -> Unit,
    onCreatePlan: (ModeRequest) -> Unit,
) {
    Scaffold(
        topBar = {
            ScreenHeader(title = mode.title, onBack = onBack)
        },
        bottomBar = {
            StickyActionBar {
                Button(
                    shapes = ButtonDefaults.shapes(),
                    onClick = { onCreatePlan(ModeRequest(mode, ModeOptions.None)) },
                    modifier = Modifier.fillMaxWidth(),
                ) { Text("Review plan") }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(mode.detail, style = MaterialTheme.typography.bodyLarge)
            if (mode == SortMode.Extension) {
                Surface(
                    color = MaterialTheme.colorScheme.tertiaryContainer,
                    contentColor = MaterialTheme.colorScheme.onTertiaryContainer,
                    shape = MaterialTheme.shapes.medium,
                ) {
                    Text(
                        "Moves every regular file into extension folders. Review the plan first.",
                        modifier = Modifier.padding(16.dp),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
            }
            val detail = when (mode) {
                SortMode.Location -> "Uses GPS metadata and the bundled offline place list. Files without a location stay in place."
                SortMode.Camera -> "Uses camera make and model from photo and video metadata. Files without camera data stay in place."
                SortMode.TypeSource -> "Groups media as Camera Photos, Screenshots, WhatsApp, Videos, or Other. Rule order is fixed."
                SortMode.Extension -> "Extension is the part after the last dot, upper-cased. Files without a valid extension use No extension."
                else -> mode.detail
            }
            Text(
                detail,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(
                "Nothing moves before you review the plan and tap Apply.",
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}
