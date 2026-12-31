@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.onebyone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.StickyActionBar
import app.sift.android.ui.model.OneByOneEditResult
import app.sift.android.ui.model.OneByOneOptionsUi

@Composable
fun OneByOneScreen(
    options: OneByOneOptionsUi,
    onToggleIncludeSorted: (Boolean) -> Unit,
    onBack: () -> Unit,
    onDone: () -> Unit,
    onStart: () -> Unit = onDone,
    onAddSlot: (String, String) -> OneByOneEditResult = { _, _ -> OneByOneEditResult() },
    onRemoveSlot: (String) -> Unit = {},
) {
    var showAddDialog by remember { mutableStateOf(false) }

    Scaffold(
        topBar = {
            ScreenHeader(
                title = "One by one",
                subtitle = "Each tap moves one file now.",
                onBack = onBack,
            )
        },
        bottomBar = {
            StickyActionBar {
                Button(
                    shapes = ButtonDefaults.shapes(),
                    onClick = onStart,
                    enabled = options.queueCount > 0,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(if (options.queueCount == 0) "No files in this queue" else "Start One by one")
                }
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
                "Moves one file at a time. There is no plan for the whole folder. Undo last stays on screen.",
                style = MaterialTheme.typography.bodyLarge,
            )
            Text(
                "${options.queueCount} files in this queue",
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.semantics { heading() },
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text("Include sorted files", style = MaterialTheme.typography.titleMedium)
                    Text(
                        "Adds files already sorted into sift folders. Protected folders stay excluded.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Switch(
                    checked = options.includeSorted,
                    onCheckedChange = onToggleIncludeSorted,
                    modifier = Modifier.semantics {
                        contentDescription = "Include sorted files"
                    },
                )
            }
            Text(
                "Off by default. The queue scans files outside managed sort trees. This option adds managed sort media only.",
                style = MaterialTheme.typography.bodyMedium,
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "Targets",
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.weight(1f).semantics { heading() },
                )
                TextButton(shapes = ButtonDefaults.shapes(), onClick = { showAddDialog = true }) { Text("Add target") }
            }
            options.slots.forEach { slot ->
                Surface(
                    color = MaterialTheme.colorScheme.surfaceVariant,
                    shape = MaterialTheme.shapes.medium,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        modifier = Modifier.padding(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(slot.name, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                            Text(
                                if (slot.external) "${slot.path} · Outside library" else slot.path,
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        TextButton(
                            shapes = ButtonDefaults.shapes(),
                            onClick = { onRemoveSlot(slot.name) },
                            modifier = Modifier.semantics {
                                contentDescription = "Remove target ${slot.name}"
                            },
                        ) { Text("Remove") }
                    }
                }
            }
            Text(
                "${options.slots.size} of ${options.maxSlots} targets. Targets inside protected folders are refused.",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (showAddDialog) {
                AddTargetPanel(
                    onAdd = { name, path ->
                        val result = onAddSlot(name, path)
                        if (result.error == null) {
                            showAddDialog = false
                        }
                        result
                    },
                    onCancel = { showAddDialog = false },
                )
            }
            Text(
                "One by one writes every move to History. Protected folders stay excluded even with Include sorted files on.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun AddTargetPanel(
    onAdd: (String, String) -> OneByOneEditResult,
    onCancel: () -> Unit,
) {
    var name by remember { mutableStateOf("") }
    var path by remember { mutableStateOf("") }
    var error by remember { mutableStateOf<String?>(null) }
    Surface(
        color = MaterialTheme.colorScheme.surfaceVariant,
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                "Choose a folder inside or outside the library. Protected sift folders are refused.",
                style = MaterialTheme.typography.bodyMedium,
            )
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                label = { Text("Target name") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("slot-name"),
            )
            OutlinedTextField(
                value = path,
                onValueChange = { path = it },
                label = { Text("Folder path") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("slot-path"),
            )
            if (error != null) {
                Text(error.orEmpty(), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.error)
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Button(
                    shapes = ButtonDefaults.shapes(),
                    onClick = {
                        val result = onAdd(name, path)
                        error = result.error
                    },
                    enabled = name.isNotBlank() && path.isNotBlank(),
                    modifier = Modifier.weight(1f).testTag("add-target-confirm"),
                ) { Text("Add target") }
                OutlinedButton(
                    shapes = ButtonDefaults.shapes(),
                    onClick = onCancel,
                    modifier = Modifier.weight(1f),
                ) { Text("Cancel") }
            }
        }
    }
}
