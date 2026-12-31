@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.onebyone

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.StickyActionBar
import app.sift.android.ui.model.OneByOneQueueItemUi
import app.sift.android.ui.model.OneByOneSessionUi
import app.sift.android.ui.model.OneByOneSlotUi
import app.sift.android.ui.model.QueuePreviewKind

@Composable
fun OneByOneViewerScreen(
    session: OneByOneSessionUi,
    slots: List<OneByOneSlotUi>,
    onMoveHere: (String) -> Unit,
    onNotNeeded: () -> Unit,
    onSkip: () -> Unit,
    onPrevious: () -> Unit,
    onUndoLast: () -> Unit,
    onFinish: () -> Unit,
    onExit: () -> Unit,
) {
    if (session.finished) {
        OneByOneResult(session = session, onDone = onExit)
        return
    }

    var selectedSlotName by remember(slots) { mutableStateOf(slots.firstOrNull()?.name.orEmpty()) }
    if (slots.isNotEmpty() && slots.none { it.name == selectedSlotName }) {
        selectedSlotName = slots.first().name
    }

    Scaffold(
        topBar = {
            ScreenHeader(
                title = "One by one",
                subtitle = "Each tap moves one file now.",
                onBack = onExit,
            )
        },
        bottomBar = {
            StickyActionBar {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(
                        shapes = ButtonDefaults.shapes(),
                        onClick = { onMoveHere(selectedSlotName) },
                        enabled = selectedSlotName.isNotBlank(),
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text("Move here") }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        OutlinedButton(
                            shapes = ButtonDefaults.shapes(),
                            onClick = onNotNeeded,
                            modifier = Modifier.weight(1f),
                        ) { Text("Not needed") }
                        OutlinedButton(
                            shapes = ButtonDefaults.shapes(),
                            onClick = onSkip,
                            modifier = Modifier.weight(1f),
                        ) { Text("Skip") }
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        OutlinedButton(
                            shapes = ButtonDefaults.shapes(),
                            onClick = onPrevious,
                            enabled = session.position > 1,
                            modifier = Modifier.weight(1f),
                        ) { Text("Previous") }
                        OutlinedButton(
                            shapes = ButtonDefaults.shapes(),
                            onClick = onUndoLast,
                            enabled = session.canUndoLast,
                            modifier = Modifier.weight(1f),
                        ) { Text("Undo last") }
                    }
                    TextButton(
                        shapes = ButtonDefaults.shapes(),
                        onClick = onFinish,
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text("Done") }
                }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                "File ${session.position} of ${session.total}",
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.semantics { heading() },
            )
            val item = session.current
            if (item == null) {
                Text("No files left in this queue.", style = MaterialTheme.typography.bodyLarge)
            } else {
                PreviewCard(item)
                Text(item.name, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.SemiBold)
                Text(
                    item.path,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (session.message != null) {
                Surface(
                    color = MaterialTheme.colorScheme.secondaryContainer,
                    contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                    shape = MaterialTheme.shapes.medium,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(session.message, modifier = Modifier.padding(12.dp), style = MaterialTheme.typography.bodyMedium)
                }
            }
            Text(
                "Choose a target folder",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.semantics { heading() },
            )
            if (slots.isEmpty()) {
                Text(
                    "Add a target folder before moving files. Not needed is still available.",
                    style = MaterialTheme.typography.bodyMedium,
                )
            } else {
                Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    slots.forEach { slot ->
                        val selected = slot.name == selectedSlotName
                        Surface(
                            modifier = Modifier
                                .fillMaxWidth()
                                .selectable(
                                    selected = selected,
                                    onClick = { selectedSlotName = slot.name },
                                    role = Role.RadioButton,
                                ),
                            color = if (selected) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surfaceVariant,
                            shape = MaterialTheme.shapes.medium,
                        ) {
                            Row(Modifier.padding(12.dp), verticalAlignment = Alignment.CenterVertically) {
                                RadioButton(selected = selected, onClick = null)
                                Column(Modifier.padding(start = 12.dp)) {
                                    Text(slot.name, style = MaterialTheme.typography.bodyLarge)
                                    Text(
                                        if (slot.external) "${slot.path} · Outside library" else slot.path,
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                        }
                    }
                }
            }
            Text(
                "Moved ${session.movedCount} files so far.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun PreviewCard(item: OneByOneQueueItemUi) {
    val label = when (item.previewKind) {
        QueuePreviewKind.Photo -> "Photo preview"
        QueuePreviewKind.Video -> "Video preview"
        QueuePreviewKind.Placeholder -> "No preview for this file type"
    }
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 160.dp),
        contentAlignment = Alignment.Center,
    ) {
        Surface(
            color = MaterialTheme.colorScheme.tertiaryContainer,
            contentColor = MaterialTheme.colorScheme.onTertiaryContainer,
            shape = MaterialTheme.shapes.large,
            modifier = Modifier.fillMaxSize(),
        ) {
            Box(contentAlignment = Alignment.Center) {
                Text(label, modifier = Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
            }
        }
    }
}

@Composable
private fun OneByOneResult(
    session: OneByOneSessionUi,
    onDone: () -> Unit,
) {
    Scaffold(
        topBar = { ScreenHeader(title = "One by one", onBack = onDone) },
        bottomBar = {
            StickyActionBar {
                Button(shapes = ButtonDefaults.shapes(), onClick = onDone, modifier = Modifier.fillMaxWidth()) { Text("Done") }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier.padding(padding).padding(24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                if (session.movedCount > 0) "Moved ${session.movedCount} files" else "No files moved",
                style = MaterialTheme.typography.headlineMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Text(session.message ?: "Session finished.", style = MaterialTheme.typography.bodyLarge)
            Text(
                "This session is in History and can be undone there.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
