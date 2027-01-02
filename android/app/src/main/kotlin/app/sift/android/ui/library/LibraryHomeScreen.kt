@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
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
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sift.android.data.JobProgress
import app.sift.android.ui.components.BlankScreenHeader
import app.sift.android.ui.components.SmallMorphCookie
import app.sift.android.ui.components.PillGroup
import app.sift.android.ui.components.pressScale
import app.sift.android.ui.model.LibraryChoiceUi
import app.sift.android.ui.model.LibraryStatus
import app.sift.android.ui.model.LibrarySummary

data class SorterViewState(
    val dateRule: String = "week",
    val includeAllFiles: Boolean = false,
    val scanning: Boolean = false,
    val scanProgress: JobProgress? = null,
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
    PullRefreshBox(scanning = sorter.scanning, onRescan = onRescan) { scrollState ->
        Column(Modifier.fillMaxSize()) {
            BlankScreenHeader()
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .verticalScroll(scrollState)
                    .padding(horizontal = 16.dp)
                    .padding(top = 4.dp, bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
            LibraryCard(
                library = library,
                scanning = sorter.scanning,
                scanProgress = sorter.scanProgress,
                onChooseLibrary = onChooseLibrary,
                onStopScan = onStopScan,
                onRescan = onRescan,
            )

            if (recentLibraries.isNotEmpty()) {
                PillGroup(
                    options = recentLibraries,
                    selected = recentLibraries.firstOrNull { it.selected },
                    onSelect = { onSelectLibrary(it.path) },
                    modifier = Modifier.fillMaxWidth(),
                ) { item, _ ->
                    Icon(Icons.Rounded.Folder, contentDescription = null)
                    Text(item.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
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
                PillGroup(
                    options = dateRules,
                    selected = selected,
                    onSelect = { onSelectDateRule(it.key) },
                    modifier = Modifier.fillMaxWidth(),
                ) { rule, _ ->
                    Text(rule.label)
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
                    modifier = Modifier.heightIn(min = 44.dp),
                    label = {
                        ProvideTextStyle(
                            MaterialTheme.typography.labelLarge.copy(
                                fontSize = 15.sp,
                                fontWeight = FontWeight.Medium,
                            )
                        ) {
                            Row(Modifier.padding(horizontal = 4.dp, vertical = 4.dp)) {
                                Text("All files")
                            }
                        }
                    },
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
}

@Composable
private fun PullRefreshBox(
    scanning: Boolean,
    onRescan: () -> Unit,
    content: @Composable (ScrollState) -> Unit,
) {
    val scrollState = rememberScrollState()
    var pull by remember { mutableFloatStateOf(0f) }
    var gestureRefresh by remember { mutableStateOf(false) }
    val density = LocalDensity.current
    val threshold = with(density) { 96.dp.toPx() }
    val maxDrop = with(density) {
        (LocalConfiguration.current.screenHeightDp.dp * 0.22f).toPx()
    }
    val currentScanning by rememberUpdatedState(scanning)
    val currentOnRescan by rememberUpdatedState(onRescan)
    LaunchedEffect(scanning) {
        if (!scanning) gestureRefresh = false
    }
    Box(
        modifier = Modifier
            .fillMaxSize()
            .testTag("sort-home-scroll")
            .pointerInput(threshold) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                    if (currentScanning || scrollState.value != 0) return@awaitEachGesture
                    var total = 0f
                    while (true) {
                        val event = awaitPointerEvent(PointerEventPass.Initial)
                        val change = event.changes.firstOrNull { it.id == down.id } ?: break
                        if (!change.pressed) {
                            if (!currentScanning && total >= threshold) {
                                gestureRefresh = true
                                currentOnRescan()
                            }
                            pull = 0f
                            break
                        }
                        total = (total + change.positionChange().y).coerceAtLeast(0f)
                        pull = (total / threshold).coerceIn(0f, 1.4f)
                    }
                }
            },
    ) {
        content(scrollState)
        if (pull > 0f || (scanning && gestureRefresh)) {
            val reveal = if (scanning) 1f else (pull / 1f).coerceIn(0f, 1f)
            Box(
                modifier = Modifier
                    .align(Alignment.TopCenter)
                    .statusBarsPadding()
                    .padding(top = 12.dp)
                    .graphicsLayer {
                        alpha = reveal
                        scaleX = 0.75f + 0.25f * reveal
                        scaleY = 0.75f + 0.25f * reveal
                        translationY = if (scanning) maxDrop else reveal * maxDrop
                    },
            ) {
                SmallMorphCookie(active = scanning, progress = reveal)
            }
        }
    }
}

@Composable
private fun LibraryCard(
    library: LibrarySummary,
    scanning: Boolean,
    scanProgress: JobProgress?,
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
                val progress = scanProgress
                if (progress != null && progress.total > 0) {
                    LinearProgressIndicator(
                        progress = { (progress.done.toFloat() / progress.total).coerceIn(0f, 1f) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                } else {
                    LinearProgressIndicator(Modifier.fillMaxWidth())
                }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        if (progress != null && progress.total > 0) {
                            val label = progress.message.ifBlank { progress.phase }.ifBlank { "Scanning files" }
                            "$label · ${progress.done} of ${progress.total}"
                        } else {
                            "Scanning files"
                        },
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
