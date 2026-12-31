@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LargeFlexibleTopAppBar
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.sift.android.ui.model.DatePreset
import app.sift.android.ui.model.LibraryStatus
import app.sift.android.ui.model.LibrarySummary
import app.sift.android.ui.model.LibraryToolsSummary

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryHomeScreen(
    library: LibrarySummary,
    presets: List<DatePreset>,
    selectedPreset: String,
    tools: LibraryToolsSummary,
    onSelectPreset: (String) -> Unit,
    onReviewPlan: () -> Unit,
    onTrash: () -> Unit,
    onMoreWays: () -> Unit = {},
    onDuplicates: () -> Unit = {},
) {
    Column(Modifier.fillMaxWidth()) {
        LargeFlexibleTopAppBar(
            title = {
                Text(
                    library.name,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            },
            subtitle = {
                Text(
                    "${library.path} · ${library.fileCountLabel} · ${library.scanState}",
                    maxLines = 3,
                    overflow = TextOverflow.Ellipsis,
                )
            },
        )
        Column(
            modifier = Modifier
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp)
                .padding(bottom = 112.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            if (library.status != LibraryStatus.Ready) {
                LibraryStatusCard(library.status)
            }

            Card(
                colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.primaryContainer),
            ) {
                Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text(
                        "Sort by date",
                        style = MaterialTheme.typography.headlineMedium,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.semantics { heading() },
                    )
                    Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        presets.forEach { preset ->
                            val selected = preset.title == selectedPreset
                            Surface(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .selectable(
                                        selected = selected,
                                        onClick = { onSelectPreset(preset.title) },
                                        role = Role.RadioButton,
                                    ),
                                color = if (selected) {
                                    MaterialTheme.colorScheme.primary
                                } else {
                                    MaterialTheme.colorScheme.surface
                                },
                                contentColor = if (selected) {
                                    MaterialTheme.colorScheme.onPrimary
                                } else {
                                    MaterialTheme.colorScheme.onSurface
                                },
                                shape = MaterialTheme.shapes.large,
                            ) {
                                Row(
                                    modifier = Modifier.padding(14.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    RadioButton(
                                        selected = selected,
                                        onClick = null,
                                        colors = androidx.compose.material3.RadioButtonDefaults.colors(
                                            selectedColor = MaterialTheme.colorScheme.onPrimary,
                                            unselectedColor = MaterialTheme.colorScheme.onSurface,
                                        ),
                                    )
                                    Column(Modifier.padding(start = 12.dp).weight(1f)) {
                                        Text(
                                            preset.title,
                                            style = MaterialTheme.typography.titleMedium,
                                            fontWeight = FontWeight.SemiBold,
                                        )
                                        Text(preset.meaning, style = MaterialTheme.typography.bodySmall)
                                    }
                                }
                            }
                        }
                    }
                    presets.firstOrNull { it.title == selectedPreset }?.let { preset ->
                        Text(
                            "Goes to ${preset.destinationExample}",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onPrimaryContainer,
                        )
                    }
                    Button(shapes = ButtonDefaults.shapes(), onClick = onReviewPlan, modifier = Modifier.fillMaxWidth()) {
                        Text("Review plan")
                    }
                }
            }

            ToolRow(
                title = "More ways to sort",
                detail = "Events, Location, Camera, Type, Extension, Date all files, and One by one.",
                onClick = onMoreWays,
            )

            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    "Library tools",
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.semantics { heading() },
                )
                ToolRow(
                    title = "Duplicates",
                    detail = "Find exact copies and near matches. Review before cleanup.",
                    onClick = onDuplicates,
                )
                ToolRow(
                    title = "Trash",
                    detail = "No trashed copies yet. Cleanup copies will appear here.",
                    onClick = onTrash,
                )
            }
        }
    }
}

@Composable
private fun LibraryStatusCard(status: LibraryStatus) {
    val text = when (status) {
        LibraryStatus.Ready -> return
        LibraryStatus.MissingRoot -> "Library folder is missing or offline. History stays available."
        LibraryStatus.AccessRevoked -> "File access was revoked. Restore access to scan or apply."
        LibraryStatus.Busy -> "sift CLI is using this library. Wait for it to finish."
        LibraryStatus.NewerState -> "This library uses a newer state format. Update sift. It is read-only."
    }
    Surface(
        color = MaterialTheme.colorScheme.errorContainer,
        contentColor = MaterialTheme.colorScheme.onErrorContainer,
        shape = MaterialTheme.shapes.medium,
    ) {
        Text(text, modifier = Modifier.padding(16.dp), style = MaterialTheme.typography.bodyMedium)
    }
}

@Composable
private fun ToolRow(title: String, detail: String, onClick: () -> Unit) {
    Surface(
        modifier = Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick),
        color = MaterialTheme.colorScheme.surfaceVariant,
        shape = MaterialTheme.shapes.medium,
    ) {
        Column(Modifier.padding(16.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Text(detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}
