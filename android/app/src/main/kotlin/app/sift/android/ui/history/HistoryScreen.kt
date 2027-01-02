@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.history

import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Archive
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Unarchive
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenuPopup
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.DropdownMenuGroup
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuDefaults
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
import app.sift.android.ui.components.PillGroup
import app.sift.android.ui.components.PlanItemRow
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.model.HistoryFilter
import app.sift.android.ui.model.HistoryOperationUi
import app.sift.android.ui.model.OperationDetailUi
import app.sift.android.ui.model.OperationStatus

@Composable
fun HistoryScreen(
    operations: List<HistoryOperationUi>,
    filter: HistoryFilter,
    onFilter: (HistoryFilter) -> Unit,
    onOpen: (String) -> Unit,
    onUndo: (String) -> Unit,
    onArchive: (String) -> Unit,
    onUnarchive: (String) -> Unit = {},
    onDeleteArchived: (String) -> Unit = {},
    onLoadMore: (() -> Unit)? = null,
    hasMore: Boolean = false,
    loadingMore: Boolean = false,
    onBack: (() -> Unit)? = null,
) {
    Column(Modifier.fillMaxSize()) {
        ScreenHeader(title = "History", subtitle = "Recent sorts and cleanups", onBack = onBack)
        PillGroup(
            options = HistoryFilter.entries,
            selected = filter,
            onSelect = onFilter,
            modifier = Modifier.padding(horizontal = 16.dp),
        ) { item, _ ->
            Text(item.label)
        }
        if (operations.isEmpty()) {
            Column(Modifier.padding(24.dp)) {
                Text(
                    "No operations yet.",
                    style = MaterialTheme.typography.headlineSmall,
                    fontWeight = FontWeight.SemiBold,
                )
                Text("Sorts and cleanups appear here.", style = MaterialTheme.typography.bodyLarge)
            }
        } else {
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = androidx.compose.foundation.layout.PaddingValues(
                    start = 16.dp, end = 16.dp, top = 16.dp, bottom = 96.dp,
                ),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                items(operations, key = { it.id }) { operation ->
                    HistoryCard(
                        operation = operation,
                        onOpen = { onOpen(operation.id) },
                        onUndo = { onUndo(operation.id) },
                        onArchive = { onArchive(operation.id) },
                        onUnarchive = { onUnarchive(operation.id) },
                        onDeleteArchived = { onDeleteArchived(operation.id) },
                    )
                }
                if (hasMore && onLoadMore != null) {
                    item {
                        TextButton(
                            shapes = ButtonDefaults.shapes(),
                            enabled = !loadingMore,
                            onClick = onLoadMore,
                            modifier = Modifier.fillMaxWidth(),
                        ) { Text(if (loadingMore) "Loading…" else "Load more") }
                    }
                }
            }
        }
    }
}

@Composable
private fun HistoryCard(
    operation: HistoryOperationUi,
    onOpen: () -> Unit,
    onUndo: () -> Unit,
    onArchive: () -> Unit,
    onUnarchive: () -> Unit,
    onDeleteArchived: () -> Unit,
) {
    var menu by remember { mutableStateOf(false) }
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(role = Role.Button, onClick = onOpen),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
    ) {
        Column(Modifier.padding(16.dp)) {
            Row(verticalAlignment = Alignment.Top) {
                Column(Modifier.weight(1f)) {
                    Text(operation.type, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
                    Text(operation.countLabel, style = MaterialTheme.typography.bodyLarge)
                    Text(
                        "${operation.timeLabel} · ${operation.libraryName}" +
                            (operation.trashLabel?.let { " · $it" } ?: ""),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Surface(
                    color = if (operation.needsAttention) MaterialTheme.colorScheme.errorContainer else MaterialTheme.colorScheme.secondaryContainer,
                    contentColor = if (operation.needsAttention) MaterialTheme.colorScheme.onErrorContainer else MaterialTheme.colorScheme.onSecondaryContainer,
                    shape = MaterialTheme.shapes.small,
                ) {
                    Text(
                        operation.status.label,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                        style = MaterialTheme.typography.labelMedium,
                    )
                }
            }
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (operation.status == OperationStatus.Done || operation.status == OperationStatus.Stopped) {
                    TextButton(shapes = ButtonDefaults.shapes(), onClick = onUndo) { Text("Undo this...") }
                }
                Spacer(Modifier.weight(1f))
                if (!operation.archived) {
                    Box {
                        IconButton(shapes = IconButtonDefaults.shapes(), onClick = { menu = true }) {
                            Icon(Icons.Default.MoreVert, contentDescription = "More actions for ${operation.type}")
                        }
                        DropdownMenuPopup(expanded = menu, onDismissRequest = { menu = false }) {
                            DropdownMenuGroup(shapes = MenuDefaults.groupShapes()) {
                                DropdownMenuItem(
                                    text = { Text("Archive") },
                                    leadingIcon = {
                                        Icon(Icons.Default.Archive, contentDescription = null)
                                    },
                                    shape = MenuDefaults.leadingItemShape,
                                    onClick = {
                                        menu = false
                                        onArchive()
                                    },
                                )
                            }
                        }
                    }
                }
            }
            if (operation.archived) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    TextButton(shapes = ButtonDefaults.shapes(), onClick = onUnarchive) {
                        Icon(Icons.Default.Unarchive, contentDescription = null)
                        Text("Unarchive", modifier = Modifier.padding(start = 6.dp))
                    }
                    TextButton(
                        shapes = ButtonDefaults.shapes(),
                        onClick = onDeleteArchived,
                        colors = ButtonDefaults.textButtonColors(
                            contentColor = MaterialTheme.colorScheme.error,
                        ),
                    ) {
                        Icon(Icons.Default.Delete, contentDescription = null)
                        Text("Delete permanently", modifier = Modifier.padding(start = 6.dp))
                    }
                }
            }
        }
    }
}

@Composable
fun OperationDetailScreen(
    detail: OperationDetailUi?,
    onBack: () -> Unit,
    onUndo: (String) -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        ScreenHeader(
            title = detail?.operation?.type ?: "Operation",
            subtitle = detail?.operation?.let { "${it.countLabel} · ${it.timeLabel}" },
            onBack = onBack,
        )
        if (detail == null) {
            Text("This operation is not in the current library.", modifier = Modifier.padding(16.dp))
            return@Column
        }
        var showLog by remember { mutableStateOf(false) }
        Column(
            modifier = Modifier
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    detail.operation.status.label,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.weight(1f),
                )
                Text(detail.planType, style = MaterialTheme.typography.bodyMedium)
            }
            if (detail.errors.isNotEmpty()) {
                Text("These files need attention", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
                detail.errors.forEach { error ->
                    Surface(
                        color = MaterialTheme.colorScheme.errorContainer,
                        contentColor = MaterialTheme.colorScheme.onErrorContainer,
                        shape = MaterialTheme.shapes.medium,
                    ) {
                        Column(Modifier.padding(12.dp)) {
                            Text(error.plainText, style = MaterialTheme.typography.bodyMedium)
                            Text(error.code, style = MaterialTheme.typography.labelSmall)
                        }
                    }
                }
            }
            Text("Moves", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
            detail.items.forEach { item ->
                PlanItemRow(item)
            }
            if (detail.operation.status == OperationStatus.Done || detail.operation.status == OperationStatus.Stopped) {
                TextButton(shapes = ButtonDefaults.shapes(), onClick = { onUndo(detail.operation.id) }) {
                    Text("Review undo")
                }
            }
            if (detail.operation.status == OperationStatus.Undone) {
                TextButton(shapes = ButtonDefaults.shapes(), onClick = { onUndo(detail.operation.id) }) {
                    Text("Redo")
                }
            }
            TextButton(shapes = ButtonDefaults.shapes(), onClick = { showLog = !showLog }) {
                Text(if (showLog) "Hide log details" else "Open log details")
            }
            if (showLog) {
                Text(
                    "operation ${detail.operation.id}\nstate ${detail.operation.status.name.lowercase()}\nlibrary ${detail.operation.libraryName}",
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}
