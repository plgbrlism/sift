@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.duplicates

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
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
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.StickyActionBar
import app.sift.android.ui.components.exactBytes
import app.sift.android.ui.model.DuplicateCopyUi
import app.sift.android.ui.model.DuplicateFilter
import app.sift.android.ui.model.DuplicateGroupUi
import app.sift.android.ui.model.DuplicateKind
import app.sift.android.ui.model.DuplicatePlanUi
import app.sift.android.ui.model.ReviewState

@Composable
fun DuplicateReviewScreen(
    plan: DuplicatePlanUi?,
    filter: DuplicateFilter,
    groups: List<DuplicateGroupUi>,
    onFilter: (DuplicateFilter) -> Unit,
    onPlanDuplicates: () -> Unit,
    onBack: () -> Unit,
    onLoadMoreCopies: (String) -> Unit,
    onDecide: (String, String, ReviewState) -> Unit,
    onKeepAll: (String) -> Unit,
    onRemoveAllExact: (String) -> Unit,
    onReviewCleanPlan: () -> Unit,
) {
    if (plan == null) {
        Scaffold(
            topBar = { ScreenHeader(title = "Duplicate cleanup", onBack = onBack) },
            bottomBar = {
                StickyActionBar {
                    Button(shapes = ButtonDefaults.shapes(), onClick = onPlanDuplicates, modifier = Modifier.fillMaxWidth()) {
                        Text("Plan duplicates")
                    }
                }
            },
        ) { padding ->
            Column(
                modifier = Modifier.padding(padding).padding(24.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Text(
                    "Find exact copies and near matches.",
                    style = MaterialTheme.typography.headlineSmall,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.semantics { heading() },
                )
                Text(
                    "sift does not move or remove anything until you review a clean plan and apply it. Copies go to Trash.",
                    style = MaterialTheme.typography.bodyLarge,
                )
                Text(
                    "Near duplicates need review. Similar photos stay in place by default.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        return
    }

    Scaffold(
        topBar = {
            ScreenHeader(
                title = "Duplicate cleanup",
                subtitle = "${plan.exactGroups} exact groups · ${plan.needsReviewGroups} need review",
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
                    ) { Text("Review clean plan") }
                }
            }
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            Row(
                modifier = Modifier
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                DuplicateFilter.entries.forEach { item ->
                    FilterChip(
                        shapes = FilterChipDefaults.shapes(),
                        selected = filter == item,
                        onClick = { onFilter(item) },
                        label = { Text(item.label) },
                    )
                }
            }
            if (filter == DuplicateFilter.NeedsReview) {
                Surface(
                    color = MaterialTheme.colorScheme.tertiaryContainer,
                    contentColor = MaterialTheme.colorScheme.onTertiaryContainer,
                    shape = MaterialTheme.shapes.medium,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                ) {
                    Text(
                        "Similar photos need review. sift does not remove them by default.",
                        modifier = Modifier.padding(12.dp),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
            }
            if (groups.isEmpty()) {
                Text(
                    if (filter == DuplicateFilter.ExactCopies) "No exact copies found." else "No near duplicates need review.",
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
                            onLoadMore = { onLoadMoreCopies(group.id) },
                            onDecide = { copyId, state -> onDecide(group.id, copyId, state) },
                            onKeepAll = { onKeepAll(group.id) },
                            onRemoveAllExact = { onRemoveAllExact(group.id) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun DuplicateGroupCard(
    group: DuplicateGroupUi,
    onLoadMore: () -> Unit,
    onDecide: (String, ReviewState) -> Unit,
    onKeepAll: () -> Unit,
    onRemoveAllExact: () -> Unit,
) {
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceVariant),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(
                "${group.kind.label} · ${group.copyCount} ${if (group.copyCount == 1) "copy" else "copies"}",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.SemiBold,
            )
            if (group.note != null) {
                Text(
                    group.note,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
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
                if (group.kind == DuplicateKind.Exact) {
                    OutlinedButton(
                        shapes = ButtonDefaults.shapes(),
                        onClick = onRemoveAllExact,
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text("Remove all exact copies") }
                }
            }
        }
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
        copy.resolution?.let { add(it) }
        copy.matchDistance?.let { add("Match distance $it") }
    }
    return parts.joinToString(" · ")
}
