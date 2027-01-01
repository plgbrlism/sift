@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CalendarMonth
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.BlankScreenHeader
import app.sift.android.ui.components.pressScale
import app.sift.android.ui.model.LibraryChoiceUi
import app.sift.android.ui.model.LibraryStatus
import app.sift.android.ui.model.LibrarySummary

data class SorterViewState(
    val dateRule: String = "week",
    val includeAllFiles: Boolean = false,
    val scanning: Boolean = false,
)

private data class DateRuleInfo(
    val key: String,
    val label: String,
    val detail: String,
    val destination: String,
)

private val dateRules = listOf(
    DateRuleInfo("week", "Week", "One folder for each week of the month.", "2026 / December / Week 2"),
    DateRuleInfo("month", "Month", "One folder for each month.", "2026 / December"),
    DateRuleInfo("year", "Year", "One folder for each year.", "2026"),
)

@Composable
fun LibraryHomeScreen(
    library: LibrarySummary,
    recentLibraries: List<LibraryChoiceUi>,
    sorter: SorterViewState,
    onChooseLibrary: () -> Unit,
    onSelectLibrary: (String) -> Unit,
    onStopScan: () -> Unit,
    onRescan: () -> Unit = {},
    onSelectDateRule: (String) -> Unit,
    onToggleIncludeAll: (Boolean) -> Unit,
    onSort: () -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        BlankScreenHeader()
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp)
                .padding(top = 4.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            LibraryCard(
                library = library,
                scanning = sorter.scanning,
                onChooseLibrary = onChooseLibrary,
                onStopScan = onStopScan,
                onRescan = onRescan,
            )

            if (recentLibraries.isNotEmpty()) {
                Row(
                    modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    recentLibraries.forEach { item ->
                        FilterChip(
                            shapes = FilterChipDefaults.shapes(),
                            selected = item.selected,
                            onClick = { onSelectLibrary(item.path) },
                            leadingIcon = { Icon(Icons.Rounded.Folder, contentDescription = null) },
                            label = { Text(item.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        )
                    }
                    FilterChip(
                        shapes = FilterChipDefaults.shapes(),
                        selected = false,
                        onClick = onChooseLibrary,
                        leadingIcon = { Icon(Icons.Rounded.Folder, contentDescription = null) },
                        label = { Text("Choose folder") },
                    )
                }
            }

            if (library.status != LibraryStatus.Ready && library.status != LibraryStatus.Busy) {
                LibraryStatusCard(library.status)
            }

            GroupCard {
                val selected = dateRules.firstOrNull { it.key == sorter.dateRule } ?: dateRules.first()
                CardTitle(
                    icon = Icons.Rounded.CalendarMonth,
                    title = "Sort by date",
                    detail = selected.detail,
                )
                Row(
                    modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    dateRules.forEach { rule ->
                        FilterChip(
                            shapes = FilterChipDefaults.shapes(),
                            selected = sorter.dateRule == rule.key,
                            onClick = { onSelectDateRule(rule.key) },
                            label = { Text(rule.label) },
                        )
                    }
                }
                Text(
                    "Goes to ${selected.destination}",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                FilterChip(
                    shapes = FilterChipDefaults.shapes(),
                    selected = sorter.includeAllFiles,
                    onClick = { onToggleIncludeAll(!sorter.includeAllFiles) },
                    label = { Text("All files") },
                )
                Text(
                    "All files sorts non-photo files by their modified date.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            Button(
                shapes = ButtonDefaults.shapes(),
                onClick = onSort,
                enabled = !sorter.scanning && library.status == LibraryStatus.Ready,
                modifier = Modifier.fillMaxWidth().testTag("sort-button"),
            ) {
                Text(if (sorter.scanning) "Scanning…" else "Sort")
            }
        }
    }
}

@Composable
private fun LibraryCard(
    library: LibrarySummary,
    scanning: Boolean,
    onChooseLibrary: () -> Unit,
    onStopScan: () -> Unit,
    onRescan: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .pressScale(interaction)
            .clickable(
                interactionSource = interaction,
                indication = null,
                role = Role.Button,
                onClick = onChooseLibrary,
            ),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
        shape = MaterialTheme.shapes.large,
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Icon(
                    Icons.Rounded.Folder,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                )
                Column(Modifier.weight(1f)) {
                    Text(
                        library.name,
                        style = MaterialTheme.typography.titleLarge,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        "${library.fileCountLabel} · ${library.scanState}",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Icon(
                    Icons.Rounded.ChevronRight,
                    contentDescription = "Change folder",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (scanning) {
                LinearProgressIndicator(Modifier.fillMaxWidth())
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        "Scanning files",
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    OutlinedButton(
                        shapes = ButtonDefaults.shapes(),
                        onClick = onStopScan,
                    ) {
                        Icon(Icons.Rounded.Stop, contentDescription = null)
                        Text("Stop", modifier = Modifier.padding(start = 6.dp))
                    }
                }
            } else {
                TextButton(
                    shapes = ButtonDefaults.shapes(),
                    onClick = onRescan,
                    enabled = library.status == LibraryStatus.Ready,
                ) {
                    Icon(Icons.Rounded.ChevronRight, contentDescription = null)
                    Text("Refresh files", modifier = Modifier.padding(start = 6.dp))
                }
            }
        }
    }
}

@Composable
private fun GroupCard(content: @Composable () -> Unit) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
        shape = MaterialTheme.shapes.large,
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
            content = { content() },
        )
    }
}

@Composable
private fun CardTitle(
    icon: androidx.compose.ui.graphics.vector.ImageVector,
    title: String,
    detail: String,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(icon, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
        Column {
            Text(
                title,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Text(
                detail,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

@Composable
private fun LibraryStatusCard(status: LibraryStatus) {
    val text = when (status) {
        LibraryStatus.Ready, LibraryStatus.Busy -> return
        LibraryStatus.MissingRoot -> "Library folder is missing or offline. History stays available."
        LibraryStatus.AccessRevoked -> "File access was revoked. Restore access to scan or apply."
        LibraryStatus.NewerState -> "This library uses a newer state format. Update sift. It is read-only."
    }
    Surface(
        color = MaterialTheme.colorScheme.errorContainer,
        shape = MaterialTheme.shapes.medium,
    ) {
        Text(text, modifier = Modifier.padding(16.dp), style = MaterialTheme.typography.bodyMedium)
    }
}
