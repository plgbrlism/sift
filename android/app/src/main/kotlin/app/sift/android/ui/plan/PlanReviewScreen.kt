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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.withFrameNanos
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.platform.testTag
import app.sift.android.ui.components.MediaGrid
import app.sift.android.ui.components.PlanCountText
import app.sift.android.ui.components.displayDestination
import app.sift.android.ui.components.PlanGroupRow
import app.sift.android.ui.components.PlanItemRow
import app.sift.android.ui.components.PlanStatsRow
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.SiftLoading
import app.sift.android.ui.components.WarningCard
import app.sift.android.ui.model.PlanAction
import app.sift.android.ui.model.PlanCapabilities
import app.sift.android.ui.model.PlanEdit
import app.sift.android.ui.model.PlanGroupUi
import app.sift.android.ui.model.PlanItemUi
import app.sift.android.ui.model.PlanItemsPageUi
import app.sift.android.ui.model.PlanSummaryUi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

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
    loadItemsPage: (String, Int, Int) -> PlanItemsPageUi,
    onPreviewEdit: (PlanEdit) -> PlanSummaryUi,
    onEdit: (PlanEdit) -> Unit,
    onRefresh: () -> Unit,
    onBack: () -> Unit,
    onApply: () -> Unit,
    libraryRoot: String = "",
) {
    var editMode by remember { mutableStateOf(false) }
    var selectedGroupId by remember { mutableStateOf(groups.firstOrNull()?.id) }
    var sheetGroupId by remember { mutableStateOf<String?>(null) }
    var showAllMoves by remember { mutableStateOf(false) }
    var dialog by remember { mutableStateOf<EditDialog?>(null) }
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("sift", android.content.Context.MODE_PRIVATE) }
    val showApplyHint = remember { !prefs.getBoolean("apply_hint_seen", false) }
    androidx.compose.runtime.LaunchedEffect(Unit) {
        if (showApplyHint) prefs.edit().putBoolean("apply_hint_seen", true).apply()
    }
    val selectedGroup = groups.firstOrNull { it.id == selectedGroupId } ?: groups.firstOrNull()

    Scaffold(
        topBar = {
            ScreenHeader(
                title = summary.title,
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
                        PlanSummaryBlock(summary, editMode, editMessage, editError, showApplyHint = showApplyHint, onEditMode = { editMode = !editMode })
                    }
                    if (summary.duplicates.active || capabilities.canToggleDuplicates) {
                        item {
                            DuplicatePlanLine(
                                summary = summary,
                                editMode = editMode && capabilities.canToggleDuplicates,
                                onToggle = {
                                    onEdit(PlanEdit.RemoveExactDuplicates(!summary.duplicates.active))
                                },
                            )
                        }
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
                            loadItemsPage = loadItemsPage,
                            refreshKey = editMessage ?: editError ?: "",
                            libraryRoot = libraryRoot,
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
                    PlanSummaryBlock(summary, editMode, editMessage, editError, showApplyHint = showApplyHint, onEditMode = { editMode = !editMode })
                }
                if (summary.duplicates.active || capabilities.canToggleDuplicates) {
                    item {
                        DuplicatePlanLine(
                            summary = summary,
                            editMode = editMode && capabilities.canToggleDuplicates,
                            onToggle = {
                                onEdit(PlanEdit.RemoveExactDuplicates(!summary.duplicates.active))
                            },
                        )
                    }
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
                val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = false)
                LaunchedEffect(group.id) {
                    withFrameNanos { }
                    sheetState.partialExpand()
                }
                ModalBottomSheet(
                    onDismissRequest = { sheetGroupId = null },
                    sheetState = sheetState,
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp)
                            .padding(bottom = 24.dp)
                            .verticalScroll(rememberScrollState()),
                    ) {
                        GroupDetail(
                            group = group,
                            loadItemsPage = loadItemsPage,
                            refreshKey = editMessage ?: editError ?: "",
                            libraryRoot = libraryRoot,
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
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp).testTag("show-all-list"),
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(bottom = 32.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    item {
                        Text(
                            "All moves",
                            style = MaterialTheme.typography.headlineSmall,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.semantics { heading() },
                        )
                    }
                    items(groups, key = { it.id }) { group ->
                        ShowAllGroupCard(
                            group = group,
                            loadItemsPage = loadItemsPage,
                            refreshKey = editMessage ?: editError ?: "",
                            libraryRoot = libraryRoot,
                            editMode = editMode,
                            onPreviewEdit = onPreviewEdit,
                            onRequestEdit = { dialog = it },
                        )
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
    showApplyHint: Boolean = false,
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
        if (showApplyHint) {
            Text(
                "Nothing has moved yet. Apply moves; Undo restores.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.primary,
            )
        }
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
                "Edit preview. Choose a folder. Then exclude or include files.",
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.primary,
            )
        }
    }
}

@Composable
private fun DuplicatePlanLine(
    summary: PlanSummaryUi,
    editMode: Boolean,
    onToggle: () -> Unit,
) {
    Surface(
        color = MaterialTheme.colorScheme.surfaceVariant,
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = Modifier.padding(12.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                if (summary.duplicates.active) {
                    "${summary.duplicates.copies} exact copies → Trash"
                } else {
                    "Exact copies kept"
                },
                style = MaterialTheme.typography.bodyMedium,
            )
            if (editMode) {
                TextButton(shapes = ButtonDefaults.shapes(), onClick = onToggle) {
                    Text(if (summary.duplicates.active) "Keep copies" else "Move copies to Trash")
                }
            }
        }
    }
}

@Composable
private fun GroupHeaderPill(
    group: PlanGroupUi,
    headline: Boolean = false,
) {
    Surface(
        shape = CircleShape,
        color = MaterialTheme.colorScheme.primaryContainer,
        contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Icon(Icons.Rounded.Folder, contentDescription = null)
            Column(Modifier.weight(1f)) {
                Text(
                    group.label,
                    style = if (headline) MaterialTheme.typography.titleLarge else MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    modifier = if (headline) Modifier.semantics { heading() } else Modifier,
                )
                Text(
                    displayDestination(group.destination),
                    style = MaterialTheme.typography.labelSmall,
                    maxLines = 1,
                    overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                )
            }
            Text(
                group.countLabel,
                style = MaterialTheme.typography.labelSmall,
                maxLines = 1,
            )
        }
    }
}

@Composable
private fun PagedMediaSection(
    groupId: String,
    loadItemsPage: (String, Int, Int) -> PlanItemsPageUi,
    libraryRoot: String,
    editMode: Boolean,
    refreshKey: String,
    onRequestEdit: (PlanItemUi) -> Unit,
    modifier: Modifier = Modifier,
) {
    var items by remember(groupId, refreshKey) { mutableStateOf<List<PlanItemUi>?>(null) }
    var nextCursor by remember(groupId, refreshKey) { mutableStateOf<Int?>(0) }
    var total by remember(groupId, refreshKey) { mutableStateOf(0) }
    var loadingMore by remember(groupId, refreshKey) { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    LaunchedEffect(groupId, refreshKey) {
        val page = withContext(Dispatchers.IO) { loadItemsPage(groupId, 0, 48) }
        items = page.items
        nextCursor = page.nextCursor
        total = page.total
    }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val loaded = items
        if (loaded == null) {
            SiftLoading(message = "Loading files", compact = true, modifier = Modifier.padding(16.dp))
        } else {
            if (loaded.isEmpty()) {
                Text("No files in this folder.", style = MaterialTheme.typography.bodyMedium)
            } else {
                MediaGrid(
                    items = loaded,
                    libraryRoot = libraryRoot,
                    editMode = editMode,
                    onRequestEdit = onRequestEdit,
                )
            }
            val cursor = nextCursor
            if (cursor != null) {
                OutlinedButton(
                    shapes = ButtonDefaults.shapes(),
                    enabled = !loadingMore,
                    onClick = {
                        if (loadingMore) return@OutlinedButton
                        loadingMore = true
                        scope.launch {
                            val page = withContext(Dispatchers.IO) {
                                loadItemsPage(groupId, cursor, 48)
                            }
                            items = (items.orEmpty() + page.items)
                            nextCursor = page.nextCursor
                            total = page.total
                            loadingMore = false
                        }
                    },
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        if (loadingMore) "Loading…" else "Show more (${loaded.size} of $total)",
                    )
                }
            }
        }
    }
}

@Composable
private fun ShowAllGroupCard(
    group: PlanGroupUi,
    loadItemsPage: (String, Int, Int) -> PlanItemsPageUi,
    refreshKey: String,
    libraryRoot: String,
    editMode: Boolean,
    onPreviewEdit: (PlanEdit) -> PlanSummaryUi,
    onRequestEdit: (EditDialog) -> Unit,
) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
        shape = MaterialTheme.shapes.large,
    ) {
        Column(Modifier.padding(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            GroupHeaderPill(group)
            PagedMediaSection(
                groupId = group.id,
                loadItemsPage = loadItemsPage,
                libraryRoot = libraryRoot,
                editMode = editMode,
                refreshKey = refreshKey,
                onRequestEdit = { item ->
                    if (item.action == PlanAction.Exclude) {
                        onRequestEdit(EditDialog.Include(item, onPreviewEdit(PlanEdit.Include(item.id))))
                    } else {
                        onRequestEdit(EditDialog.Exclude(item, onPreviewEdit(PlanEdit.Exclude(item.id))))
                    }
                },
            )
        }
    }
}

@Composable
private fun GroupDetail(
    group: PlanGroupUi,
    loadItemsPage: (String, Int, Int) -> PlanItemsPageUi,
    refreshKey: String,
    libraryRoot: String,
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
        GroupHeaderPill(group, headline = true)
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
        PagedMediaSection(
            groupId = group.id,
            loadItemsPage = loadItemsPage,
            libraryRoot = libraryRoot,
            editMode = editMode,
            refreshKey = refreshKey,
            onRequestEdit = { item ->
                if (item.action == PlanAction.Exclude) {
                    onRequestEdit(EditDialog.Include(item, onPreviewEdit(PlanEdit.Include(item.id))))
                } else {
                    onRequestEdit(EditDialog.Exclude(item, onPreviewEdit(PlanEdit.Exclude(item.id))))
                }
            },
        )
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
                        if (summary.moveCount == 0) "Nothing to move" else "Apply",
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
                TextButton(shapes = ButtonDefaults.shapes(), onClick = onShowAll) { Text("Show all") }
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


