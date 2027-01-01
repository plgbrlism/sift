@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.duplicates

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.SiftLoading
import app.sift.android.ui.components.StickyActionBar
import app.sift.android.ui.components.MediaThumbnail
import app.sift.android.ui.components.pressScale
import app.sift.android.ui.components.exactBytes
import app.sift.android.ui.model.DuplicateCopyUi
import app.sift.android.ui.model.DuplicateGroupUi
import app.sift.android.ui.model.DuplicatePlanUi
import app.sift.android.ui.model.ReviewState

@Composable
fun DuplicateReviewScreen(
    plan: DuplicatePlanUi?,
    groups: List<DuplicateGroupUi>,
    onPlanDuplicates: () -> Unit,
    onBack: () -> Unit,
    finding: Boolean = false,
    libraryRoot: String = "",
    hasMoreGroups: Boolean = false,
    onLoadMoreGroups: (() -> Unit)? = null,
    onLoadMoreCopies: (String) -> Unit,
    onDecide: (String, String, ReviewState) -> Unit,
    onKeepAll: (String) -> Unit,
    onRemoveAllExact: (String) -> Unit,
    onReviewCleanPlan: () -> Unit,
) {
    if (plan == null) {
        Scaffold(
            topBar = { ScreenHeader(title = "Duplicates", onBack = onBack) },
            bottomBar = {
                StickyActionBar {
                    Button(
                        shapes = ButtonDefaults.shapes(),
                        onClick = onPlanDuplicates,
                        enabled = !finding,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(if (finding) "Finding duplicates…" else "Find duplicates")
                    }
                }
            },
        ) { padding ->
            if (finding) {
                Box(
                    modifier = Modifier.padding(padding).fillMaxSize().padding(24.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    SiftLoading(message = "Finding exact copies")
                }
            } else {
                Column(
                    modifier = Modifier.padding(padding).padding(24.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Text(
                        "Find exact copies.",
                        style = MaterialTheme.typography.headlineSmall,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.semantics { heading() },
                    )
                    Text(
                        "Nothing moves until you review the matches. Copies go to Trash.",
                        style = MaterialTheme.typography.bodyLarge,
                    )
                }
            }
        }
        return
    }

    Scaffold(
        topBar = {
            ScreenHeader(
                title = "Duplicates",
                subtitle = "${plan.exactGroups} exact groups",
                onBack = onBack,
            )
        },
        bottomBar = {
            StickyActionBar {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(
                        if (plan.removeCount == 0) "Nothing to remove" else "${plan.removeCount} copies will move to Trash.",
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Button(
                        shapes = ButtonDefaults.shapes(),
                        onClick = onReviewCleanPlan,
                        enabled = plan.removeCount > 0,
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text("Review and remove") }
                }
            }
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            if (groups.isEmpty()) {
                Text(
                    "No exact copies found.",
                    modifier = Modifier.padding(16.dp),
                    style = MaterialTheme.typography.bodyLarge,
                )
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize().testTag("duplicate-review-list"),
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    items(groups, key = { it.id }) { group ->
                        DuplicateGroupCard(
                            group = group,
                            libraryRoot = libraryRoot,
                            onLoadMore = { onLoadMoreCopies(group.id) },
                            onDecide = { copyId, state -> onDecide(group.id, copyId, state) },
                            onKeepAll = { onKeepAll(group.id) },
                            onRemoveAllExact = { onRemoveAllExact(group.id) },
                        )
                    }
                    if (hasMoreGroups && onLoadMoreGroups != null) {
                        item {
                            TextButton(
                                shapes = ButtonDefaults.shapes(),
                                onClick = onLoadMoreGroups,
                                modifier = Modifier.fillMaxWidth(),
                            ) { Text("Load more groups") }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun DuplicateGroupCard(
    group: DuplicateGroupUi,
    libraryRoot: String,
    onLoadMore: () -> Unit,
    onDecide: (String, ReviewState) -> Unit,
    onKeepAll: () -> Unit,
    onRemoveAllExact: () -> Unit,
) {
    var preview by remember { mutableStateOf<DuplicateCopyUi?>(null) }
    preview?.let { selected ->
        AlertDialog(
            onDismissRequest = { preview = null },
            title = { Text(selected.name) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    MediaThumbnail(
                        path = selected.path,
                        libraryRoot = libraryRoot,
                        modifier = Modifier.fillMaxWidth().height(240.dp),
                        contentDescription = selected.name,
                    )
                    Text(selected.path, style = MaterialTheme.typography.bodySmall)
                    Text(detailLine(selected), style = MaterialTheme.typography.bodySmall)
                }
            },
            confirmButton = {
                TextButton(shapes = ButtonDefaults.shapes(), onClick = { preview = null }) { Text("Close") }
            },
            dismissButton = if (!selected.isKeeper) {
                {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        TextButton(
                            shapes = ButtonDefaults.shapes(),
                            onClick = {
                                onDecide(selected.id, ReviewState.Keep)
                                preview = null
                            },
                        ) { Text("Keep") }
                        TextButton(
                            shapes = ButtonDefaults.shapes(),
                            onClick = {
                                onDecide(selected.id, ReviewState.Remove)
                                preview = null
                            },
                        ) { Text("Remove") }
                    }
                }
            } else {
                null
            },
        )
    }
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(
                "${group.copyCount} ${if (group.copyCount == 1) "copy" else "copies"}",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.SemiBold,
            )
            LazyRow(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                contentPadding = PaddingValues(vertical = 2.dp),
            ) {
                item(key = "keeper") {
                    DuplicateThumbnail(
                        copy = group.keeper,
                        libraryRoot = libraryRoot,
                        badge = "Keeper",
                        isKeeper = true,
                        onClick = { preview = group.keeper },
                    )
                }
                items(group.copies, key = { it.id }) { copy ->
                    DuplicateThumbnail(
                        copy = copy,
                        libraryRoot = libraryRoot,
                        badge = when (copy.effective) {
                            ReviewState.Remove -> "Remove"
                            ReviewState.Keep -> "Keep"
                            ReviewState.Undecided -> "Undecided"
                        },
                        isKeeper = false,
                        onClick = { preview = copy },
                    )
                }
            }
            KeeperRow(group.keeper)
            if (group.copies.isEmpty()) {
                Text("No copies in this group.", style = MaterialTheme.typography.bodyMedium)
            }
            group.copies.forEach { copy ->
                CopyRow(
                    copy = copy,
                    onDecide = { state -> onDecide(copy.id, state) },
                )
            }
            if (group.copyCount > group.loadedCount) {
                TextButton(shapes = ButtonDefaults.shapes(), onClick = onLoadMore) {
                    Text("Show more copies (${group.loadedCount} of ${group.copyCount})")
                }
            }
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(
                    shapes = ButtonDefaults.shapes(),
                    onClick = onKeepAll,
                    modifier = Modifier.fillMaxWidth(),
                ) { Text("Keep all") }
                OutlinedButton(
                    shapes = ButtonDefaults.shapes(),
                    onClick = onRemoveAllExact,
                    modifier = Modifier.fillMaxWidth(),
                ) { Text("Remove all exact copies") }
            }
        }
    }
}

@Composable
private fun DuplicateThumbnail(
    copy: DuplicateCopyUi,
    libraryRoot: String,
    badge: String,
    isKeeper: Boolean,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Column(
        modifier = Modifier
            .size(width = 104.dp, height = 128.dp)
            .pressScale(interaction, pressedScale = 0.94f)
            .clickable(
                interactionSource = interaction,
                indication = null,
                onClick = onClick,
            ),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Box(
            modifier = Modifier
                .size(104.dp)
                .clip(RoundedCornerShape(16.dp)),
        ) {
            MediaThumbnail(
                path = copy.path,
                libraryRoot = libraryRoot,
                modifier = Modifier.fillMaxSize(),
                contentDescription = copy.name,
            )
            if (copy.name.substringAfterLast('.', "").lowercase() in setOf("mp4", "mov", "mkv", "webm", "m4v", "avi", "3gp")) {
                Surface(
                    color = androidx.compose.ui.graphics.Color.Black.copy(alpha = 0.62f),
                    contentColor = androidx.compose.ui.graphics.Color.White,
                    shape = CircleShape,
                    modifier = Modifier.align(Alignment.TopEnd).padding(6.dp).size(24.dp),
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Icon(Icons.Rounded.PlayArrow, contentDescription = "Video", modifier = Modifier.size(16.dp))
                    }
                }
            }
            Surface(
                color = if (isKeeper) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surface.copy(alpha = 0.88f),
                contentColor = if (isKeeper) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurface,
                shape = RoundedCornerShape(8.dp),
                modifier = Modifier.align(Alignment.BottomStart).padding(6.dp),
            ) {
                Text(
                    badge,
                    style = MaterialTheme.typography.labelSmall,
                    modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
                )
            }
        }
        Text(
            copy.name,
            style = MaterialTheme.typography.labelSmall,
            maxLines = 2,
            overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun KeeperRow(keeper: DuplicateCopyUi) {
    Surface(
        color = MaterialTheme.colorScheme.primaryContainer,
        contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text("Keeper", style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold)
            Text(keeper.name, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Text(keeper.path, style = MaterialTheme.typography.bodySmall)
            Text(detailLine(keeper), style = MaterialTheme.typography.bodySmall)
        }
    }
}

@Composable
private fun CopyRow(
    copy: DuplicateCopyUi,
    onDecide: (ReviewState) -> Unit,
) {
    Surface(
        color = MaterialTheme.colorScheme.surface,
        shape = MaterialTheme.shapes.medium,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Copy", style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.SemiBold)
            Text(copy.name, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Text(copy.path, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(detailLine(copy), style = MaterialTheme.typography.bodySmall)
            Text(
                when (copy.effective) {
                    ReviewState.Remove -> "Result: move to Trash"
                    ReviewState.Keep -> "Result: keep in place"
                    ReviewState.Undecided -> "Result: undecided"
                },
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
            )
            if (copy.effectiveNote != null) {
                Text(copy.effectiveNote, style = MaterialTheme.typography.bodySmall)
            }
            if (copy.state != ReviewState.Undecided) {
                Text(
                    "Decision: ${copy.state.name.lowercase()}",
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedButton(
                    shapes = ButtonDefaults.shapes(),
                    onClick = { onDecide(ReviewState.Keep) },
                    modifier = Modifier.weight(1f),
                ) { Text("Keep copy") }
                OutlinedButton(
                    shapes = ButtonDefaults.shapes(),
                    onClick = { onDecide(ReviewState.Remove) },
                    modifier = Modifier.weight(1f),
                ) { Text("Remove copy") }
            }
        }
    }
}

private fun detailLine(copy: DuplicateCopyUi): String {
    val parts = buildList {
        add(exactBytes(copy.sizeBytes))
    }
    return parts.joinToString(" · ")
}
