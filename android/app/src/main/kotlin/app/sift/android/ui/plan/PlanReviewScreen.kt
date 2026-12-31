@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.plan

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.PlanCountText
import app.sift.android.ui.components.PlanGroupRow
import app.sift.android.ui.components.PlanItemRow
import app.sift.android.ui.components.PlanStatsRow
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.WarningCard
import app.sift.android.ui.model.PlanAction
import app.sift.android.ui.model.PlanCapabilities
import app.sift.android.ui.model.PlanEdit
import app.sift.android.ui.model.PlanGroupUi
import app.sift.android.ui.model.PlanItemUi
import app.sift.android.ui.model.PlanSummaryUi

private sealed interface EditDialog {
    data class Exclude(val item: PlanItemUi, val preview: PlanSummaryUi) : EditDialog
    data class Include(val item: PlanItemUi, val preview: PlanSummaryUi) : EditDialog
    data class SkipGroup(val group: PlanGroupUi, val preview: PlanSummaryUi) : EditDialog
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PlanReviewScreen(
    summary: PlanSummaryUi,
    groups: List<PlanGroupUi>,
    capabilities: PlanCapabilities,
    expanded: Boolean,
    editMessage: String?,
    editError: String?,
    loadItems: (String) -> List<PlanItemUi>,
    onPreviewEdit: (PlanEdit) -> PlanSummaryUi,
    onEdit: (PlanEdit) -> Unit,
    onRefresh: () -> Unit,
    onBack: () -> Unit,
    onApply: () -> Unit,
) {
    var editMode by remember { mutableStateOf(false) }
    var selectedGroupId by remember { mutableStateOf(groups.firstOrNull()?.id) }
    var sheetGroupId by remember { mutableStateOf<String?>(null) }
    var showAllMoves by remember { mutableStateOf(false) }
    var dialog by remember { mutableStateOf<EditDialog?>(null) }
    val selectedGroup = groups.firstOrNull { it.id == selectedGroupId } ?: groups.firstOrNull()

    Scaffold(
        topBar = {
            ScreenHeader(
                title = summary.title,
                subtitle = summary.subtitle,
                onBack = onBack,
            )
        },
        bottomBar = {
            PlanBottomBar(
                summary = summary,
                editMode = editMode,
                canEdit = capabilities.canRenameGroups || capabilities.canSkipGroups,
                onEditMode = { editMode = !editMode },
                onShowAll = { showAllMoves = true },
                onRefresh = onRefresh,
                onApply = onApply,
            )
        },
    ) { padding ->
        if (expanded) {
            Row(
                modifier = Modifier
                    .padding(padding)
                    .fillMaxSize(),
            ) {
                LazyColumn(
                    modifier = Modifier.weight(0.44f).fillMaxSize(),
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    item {
                        PlanSummaryBlock(summary, editMode, editMessage, editError, onEditMode = { editMode = !editMode })
                    }
                    items(groups, key = { it.id }) { group ->
                        PlanGroupRow(
                            group = group,
                            selected = group.id == selectedGroupId,
                            onClick = { selectedGroupId = group.id },
                        )
                    }
                }
                Column(
                    modifier = Modifier
                        .weight(0.56f)
                        .fillMaxSize()
                        .verticalScroll(rememberScrollState())
                        .padding(16.dp),
                ) {
                    if (selectedGroup != null) {
                        GroupDetail(
                            group = selectedGroup,
                            items = loadItems(selectedGroup.id),
                            editMode = editMode,
                            capabilities = capabilities,
                            editMessage = editMessage,
                            editError = editError,
                            onPreviewEdit = onPreviewEdit,
                            onRequestEdit = { dialog = it },
                            onRename = { name -> onEdit(PlanEdit.RenameGroup(selectedGroup.id, name)) },
                            onSkip = {
                                dialog = EditDialog.SkipGroup(selectedGroup, onPreviewEdit(PlanEdit.SkipGroup(selectedGroup.id)))
                            },
                        )
                    } else {
                        Text("No groups in this plan.")
                    }
                }
            }
        } else {
            LazyColumn(
                modifier = Modifier.padding(padding).fillMaxSize(),
                contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                item {
                    PlanSummaryBlock(summary, editMode, editMessage, editError, onEditMode = { editMode = !editMode })
                }
                items(groups, key = { it.id }) { group ->
                    PlanGroupRow(
                        group = group,
                        selected = group.id == sheetGroupId,
                        onClick = {
                            selectedGroupId = group.id
                            sheetGroupId = group.id
                        },
                    )
                }
            }
        }

        if (sheetGroupId != null) {
            val group = groups.firstOrNull { it.id == sheetGroupId }
            if (group != null) {
                ModalBottomSheet(onDismissRequest = { sheetGroupId = null }) {
                    Column(
                        modifier = Modifier
                            .padding(horizontal = 16.dp)
                            .padding(bottom = 32.dp)
                            .verticalScroll(rememberScrollState()),
                    ) {
                        GroupDetail(
                            group = group,
                            items = loadItems(group.id),
                            editMode = editMode,
                            capabilities = capabilities,
                            editMessage = editMessage,
                            editError = editError,
                            onPreviewEdit = onPreviewEdit,
                            onRequestEdit = {
                                sheetGroupId = null
                                dialog = it
                            },
                            onRename = { name -> onEdit(PlanEdit.RenameGroup(group.id, name)) },
                            onSkip = {
                                sheetGroupId = null
                                dialog = EditDialog.SkipGroup(group, onPreviewEdit(PlanEdit.SkipGroup(group.id)))
                            },
                        )
                    }
                }
            }
        }

        if (showAllMoves) {
            ModalBottomSheet(onDismissRequest = { showAllMoves = false }) {
                LazyColumn(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = 32.dp),
                ) {
                    item {
                        Text(
                            "All moves",
                            style = MaterialTheme.typography.headlineSmall,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.semantics { heading() },
                        )
                    }
                    groups.forEach { group ->
                        item(key = "h-${group.id}") {
                            Text(
                                group.label,
                                style = MaterialTheme.typography.titleMedium,
                                modifier = Modifier.padding(top = 16.dp, bottom = 4.dp),
                            )
                        }
                        items(loadItems(group.id), key = { it.id }) { item ->
                            PlanItemRow(item)
                        }
                    }
                }
            }
        }
    }

    when (val current = dialog) {
        is EditDialog.Exclude -> ConfirmEditDialog(
            title = "Exclude ${current.item.name}?",
            text = "The file stays in place. The plan will have ${current.preview.moveCount} moves.",
            confirmLabel = "Exclude",
            onConfirm = {
                onEdit(PlanEdit.Exclude(current.item.id))
                dialog = null
            },
            onDismiss = { dialog = null },
        )
        is EditDialog.Include -> ConfirmEditDialog(
            title = "Include ${current.item.name}?",
            text = "The file will move again. The plan will have ${current.preview.moveCount} moves.",
            confirmLabel = "Include",
            onConfirm = {
                onEdit(PlanEdit.Include(current.item.id))
                dialog = null
            },
            onDismiss = { dialog = null },
        )
        is EditDialog.SkipGroup -> ConfirmEditDialog(
            title = "Skip ${current.group.label}?",
            text = "Files in this group stay in place. The plan will have ${current.preview.moveCount} moves.",
            confirmLabel = "Skip group",
            onConfirm = {
                onEdit(PlanEdit.SkipGroup(current.group.id))
                dialog = null
            },
            onDismiss = { dialog = null },
        )
        null -> Unit
    }
}

@Composable
private fun PlanSummaryBlock(
    summary: PlanSummaryUi,
    editMode: Boolean,
    editMessage: String?,
    editError: String?,
    onEditMode: () -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(
            "Library: ${summary.libraryName} · ${summary.createdLabel}",
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (summary.stale) {
            WarningCard("Files changed since this plan. Refresh the plan.")
        }
        summary.warnings.forEach { WarningCard(it) }
        PlanCountText(summary)
        PlanStatsRow(summary)
        if (editError != null) {
            WarningCard(editError)
        } else if (editMessage != null) {
            Surface(
                color = MaterialTheme.colorScheme.secondaryContainer,
                contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                shape = MaterialTheme.shapes.medium,
            ) {
                Text(
                    "${editMessage} · ${summary.moveCount} files will move",
                    modifier = Modifier.padding(12.dp),
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
        }
        if (editMode) {
            Text(
                "Edit mode. Choose a folder, then exclude or include items.",
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.primary,
            )
        }
    }
}

@Composable
private fun GroupDetail(
    group: PlanGroupUi,
    items: List<PlanItemUi>,
    editMode: Boolean,
    capabilities: PlanCapabilities,
    editMessage: String?,
    editError: String?,
    onPreviewEdit: (PlanEdit) -> PlanSummaryUi,
    onRequestEdit: (EditDialog) -> Unit,
    onRename: (String) -> Unit,
    onSkip: () -> Unit,
) {
    var renaming by remember(group.id) { mutableStateOf(false) }
    var name by remember(group.id, group.label) { mutableStateOf(group.label) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            group.label,
            style = MaterialTheme.typography.headlineSmall,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.semantics { heading() },
        )
        Text(group.destination, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(group.countLabel, style = MaterialTheme.typography.bodyMedium)
        if (editError != null) {
            WarningCard(editError)
        } else if (editMessage != null) {
            Text(
                "${editMessage} · ${group.countLabel}",
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.primary,
            )
        }
        if (editMode && capabilities.canRenameGroups) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(shapes = ButtonDefaults.shapes(), onClick = {
                    renaming = !renaming
                    name = group.label
                }) { Text(if (renaming) "Cancel rename" else "Rename group") }
                if (capabilities.canSkipGroups) {
                    OutlinedButton(shapes = ButtonDefaults.shapes(), onClick = onSkip) { Text("Skip group") }
                }
            }
        }
        if (renaming) {
            Text(
                "Folder label only. Type a name, not a path.",
                style = MaterialTheme.typography.bodySmall,
            )
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                label = { Text("Folder label") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            Button(
                shapes = ButtonDefaults.shapes(),
                onClick = {
                    renaming = false
                    onRename(name)
                },
                enabled = name.isNotBlank(),
            ) { Text("Save name") }
        }
        HorizontalDivider()
        items.forEach { item ->
            PlanItemRow(
                item = item,
                trailing = if (editMode && item.action != PlanAction.Blocked && item.action != PlanAction.Skip && item.action != PlanAction.InPlace) {
                    {
                        if (item.action == PlanAction.Exclude) {
                            TextButton(shapes = ButtonDefaults.shapes(), onClick = {
                                onRequestEdit(EditDialog.Include(item, onPreviewEdit(PlanEdit.Include(item.id))))
                            }) { Text("Include") }
                        } else {
                            TextButton(shapes = ButtonDefaults.shapes(), onClick = {
                                onRequestEdit(EditDialog.Exclude(item, onPreviewEdit(PlanEdit.Exclude(item.id))))
                            }) { Text("Exclude") }
                        }
                    }
                } else {
                    null
                },
            )
            HorizontalDivider()
        }
    }
}

@Composable
private fun PlanBottomBar(
    summary: PlanSummaryUi,
    editMode: Boolean,
    canEdit: Boolean,
    onEditMode: () -> Unit,
    onShowAll: () -> Unit,
    onRefresh: () -> Unit,
    onApply: () -> Unit,
) {
    Surface(tonalElevation = 2.dp, color = MaterialTheme.colorScheme.surface) {
        Column(Modifier.navigationBarsPadding().padding(horizontal = 16.dp, vertical = 12.dp)) {
            if (summary.stale) {
                Button(shapes = ButtonDefaults.shapes(), onClick = onRefresh, modifier = Modifier.fillMaxWidth()) { Text("Refresh plan") }
            } else {
                Button(
                    shapes = ButtonDefaults.shapes(),
                    onClick = onApply,
                    enabled = summary.moveCount > 0,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        summary.applyActionLabel
                            ?: if (summary.moveCount == 0) "Nothing to move" else "Apply ${summary.moveCount} moves",
                    )
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.Center,
            ) {
                if (canEdit && !summary.stale) {
                    TextButton(shapes = ButtonDefaults.shapes(), onClick = onEditMode) { Text(if (editMode) "Done editing" else "Edit plan") }
                }
                TextButton(shapes = ButtonDefaults.shapes(), onClick = onShowAll) { Text("Show all moves") }
            }
        }
    }
}

@Composable
private fun ConfirmEditDialog(
    title: String,
    text: String,
    confirmLabel: String,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { Text(text) },
        confirmButton = { Button(shapes = ButtonDefaults.shapes(), onClick = onConfirm) { Text(confirmLabel) } },
        dismissButton = { TextButton(shapes = ButtonDefaults.shapes(), onClick = onDismiss) { Text("Cancel") } },
    )
}


