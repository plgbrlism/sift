package app.sift.android.ui.library

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.model.SortMode

private data class WayRow(
    val title: String,
    val detail: String,
    val risk: Boolean = false,
    val mode: SortMode? = null,
    val oneByOne: Boolean = false,
)

@Composable
fun MoreWaysScreen(
    onBack: () -> Unit,
    onOneByOne: () -> Unit,
    onMode: (SortMode) -> Unit = {},
) {
    Column(Modifier.fillMaxSize()) {
        ScreenHeader(title = "More ways to sort", onBack = onBack)
        Column(
            modifier = Modifier
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp)
                .padding(bottom = 32.dp),
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            WayGroup(
                title = "By time",
                rows = listOf(
                    WayRow("One by one", "Moves one file at each tap. Choose a target per file.", oneByOne = true),
                    WayRow(
                        SortMode.Events.title,
                        SortMode.Events.detail,
                        mode = SortMode.Events,
                    ),
                    WayRow(
                        SortMode.DateAllFiles.title,
                        SortMode.DateAllFiles.detail,
                        mode = SortMode.DateAllFiles,
                    ),
                ),
                onOneByOne = onOneByOne,
                onMode = onMode,
            )
            WayGroup(
                title = "By place or device",
                rows = listOf(
                    WayRow(SortMode.Location.title, SortMode.Location.detail, mode = SortMode.Location),
                    WayRow(SortMode.Camera.title, SortMode.Camera.detail, mode = SortMode.Camera),
                ),
                onOneByOne = onOneByOne,
                onMode = onMode,
            )
            WayGroup(
                title = "By file",
                rows = listOf(
                    WayRow(SortMode.TypeSource.title, SortMode.TypeSource.detail, mode = SortMode.TypeSource),
                    WayRow(
                        SortMode.Extension.title,
                        SortMode.Extension.detail,
                        risk = true,
                        mode = SortMode.Extension,
                    ),
                ),
                onOneByOne = onOneByOne,
                onMode = onMode,
            )
        }
    }
}

@Composable
private fun WayGroup(
    title: String,
    rows: List<WayRow>,
    onOneByOne: () -> Unit,
    onMode: (SortMode) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            title,
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.semantics { heading() },
        )
        rows.forEach { row ->
            Surface(
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable(role = Role.Button) {
                        if (row.oneByOne) onOneByOne() else row.mode?.let(onMode)
                    },
                color = MaterialTheme.colorScheme.surfaceVariant,
                shape = MaterialTheme.shapes.medium,
            ) {
                Column(Modifier.padding(16.dp)) {
                    Text(row.title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    Text(row.detail, style = MaterialTheme.typography.bodyMedium)
                    if (row.risk) {
                        Text(
                            "Review the plan first.",
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                }
            }
        }
    }
}
