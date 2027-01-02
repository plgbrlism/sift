@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.trash

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenuPopup
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.DropdownMenuGroup
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuDefaults
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.exactBytes
import app.sift.android.ui.components.formatBytes
import app.sift.android.ui.model.TrashItemUi

@Composable
fun TrashScreen(
    items: List<TrashItemUi>,
    onBack: () -> Unit,
    onRestore: (Set<String>) -> Unit,
    onEmpty: (Set<String>) -> Unit,
    totalCount: Int = items.size,
    totalBytes: Long = items.sumOf { it.sizeBytes },
    onLoadMore: (() -> Unit)? = null,
    onEmptyAll: (() -> Unit)? = null,
) {
    var selected by remember { mutableStateOf(setOf<String>()) }
    var confirmIds by remember { mutableStateOf<Set<String>?>(null) }
    var confirmAll by remember { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }

    Scaffold(
        topBar = {
            ScreenHeader(
                title = "Trash",
                subtitle = "$totalCount ${if (totalCount == 1) "item" else "items"} · ${formatBytes(totalBytes)}",
                onBack = onBack,
                actions = {
                    Box {
                        IconButton(shapes = IconButtonDefaults.shapes(), onClick = { menu = true }, enabled = totalCount > 0) {
                            Icon(Icons.Default.MoreVert, contentDescription = "Trash actions")
                        }
                        DropdownMenuPopup(expanded = menu, onDismissRequest = { menu = false }) {
                        DropdownMenuGroup(shapes = MenuDefaults.groupShapes()) {
                            DropdownMenuItem(
                                text = { Text("Empty all") },
                                leadingIcon = {
                                    Icon(Icons.Rounded.Delete, contentDescription = null)
                                },
                                shape = MenuDefaults.leadingItemShape,
                                enabled = totalCount > 0,
                                onClick = {
                                    menu = false
                                    confirmIds = null
                                    confirmAll = true
                                },
                            )
                        }
                    }
                    }
                },
            )
        },
        bottomBar = {
            if (selected.isNotEmpty()) {
                Surface(tonalElevation = 2.dp, color = MaterialTheme.colorScheme.surface) {
                    Column(
                        modifier = Modifier.navigationBarsPadding().padding(horizontal = 16.dp, vertical = 12.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        OutlinedButton(
                            shapes = ButtonDefaults.shapes(),
                            onClick = { onRestore(selected) },
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text("Restore ${selected.size} ${if (selected.size == 1) "item" else "items"}")
                        }
                        Button(
                            shapes = ButtonDefaults.shapes(),
                            onClick = {
                                confirmAll = false
                                confirmIds = selected
                            },
                            colors = ButtonDefaults.buttonColors(
                                containerColor = MaterialTheme.colorScheme.error,
                                contentColor = MaterialTheme.colorScheme.onError,
                            ),
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text("Empty trash")
                        }
                    }
                }
            }
        },
    ) { padding ->
        if (items.isEmpty()) {
            Column(Modifier.padding(padding).padding(24.dp)) {
                Text("Trash is empty.", style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.SemiBold)
                Text("Copies cleaned from duplicates appear here.", style = MaterialTheme.typography.bodyLarge)
            }
        } else {
            LazyColumn(
                modifier = Modifier.padding(padding).fillMaxSize(),
                contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(items, key = { it.id }) { item ->
                    val checked = item.id in selected
                    TrashRow(
                        item = item,
                        checked = checked,
                        onToggle = {
                            selected = if (checked) selected - item.id else selected + item.id
                        },
                    )
                }
                if (onLoadMore != null && items.size < totalCount) {
                    item {
                        TextButton(
                            shapes = ButtonDefaults.shapes(),
                            onClick = onLoadMore,
                            modifier = Modifier.fillMaxWidth(),
                        ) { Text("Load more items") }
                    }
                }
            }
        }
    }

    if (confirmAll) {
        EmptyConfirmDialog(
            count = totalCount,
            bytes = totalBytes,
            onDismiss = { confirmAll = false },
            onConfirm = {
                if (onEmptyAll != null) {
                    onEmptyAll()
                } else {
                    onEmpty(items.map { it.id }.toSet())
                }
                selected = emptySet()
                confirmAll = false
            },
        )
    }
    confirmIds?.let { ids ->
        val selectedItems = items.filter { it.id in ids }
        EmptyConfirmDialog(
            count = selectedItems.size,
            bytes = selectedItems.sumOf { it.sizeBytes },
            onDismiss = { confirmIds = null },
            onConfirm = {
                onEmpty(ids)
                selected = selected - ids
                confirmIds = null
            },
        )
    }
}

@Composable
private fun TrashRow(
    item: TrashItemUi,
    checked: Boolean,
    onToggle: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(role = Role.Checkbox, onClick = onToggle)
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Checkbox(
            checked = checked,
            onCheckedChange = { onToggle() },
            modifier = Modifier.semantics {
                stateDescription = if (checked) "Selected" else "Not selected"
            },
        )
        Box(
            modifier = Modifier
                .size(48.dp)
                .padding(start = 8.dp),
            contentAlignment = Alignment.Center,
        ) {
            Surface(
                color = MaterialTheme.colorScheme.secondaryContainer,
                shape = MaterialTheme.shapes.medium,
            ) {
                Text(
                    item.name.take(1).uppercase(),
                    modifier = Modifier.padding(12.dp),
                    style = MaterialTheme.typography.titleMedium,
                )
            }
        }
        Column(Modifier.padding(start = 12.dp).weight(1f)) {
            Text(
                item.name,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                item.originalPath,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(
                "${formatBytes(item.sizeBytes)} · ${item.dateLabel}",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun EmptyConfirmDialog(
    count: Int,
    bytes: Long,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Empty trash?") },
        text = {
            Text(
                "This removes $count ${if (count == 1) "file" else "files"} (${exactBytes(bytes)}) from Trash. This cannot be undone.",
            )
        },
        confirmButton = {
            Button(
                shapes = ButtonDefaults.shapes(),
                onClick = onConfirm,
                colors = ButtonDefaults.buttonColors(
                    containerColor = MaterialTheme.colorScheme.error,
                    contentColor = MaterialTheme.colorScheme.onError,
                ),
            ) { Text("Empty trash") }
        },
        dismissButton = { TextButton(shapes = ButtonDefaults.shapes(), onClick = onDismiss) { Text("Cancel") } },
    )
}
