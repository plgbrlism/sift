@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.modes

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.StickyActionBar
import app.sift.android.ui.model.BusyDayUi

@Composable
fun BusyDaysNamesScreen(
    busyDays: List<BusyDayUi>,
    onBack: () -> Unit,
    onSkipNames: () -> Unit,
    onNext: (Map<String, String>) -> Unit,
) {
    val names = remember { mutableStateMapOf<String, String>() }
    Scaffold(
        topBar = {
            ScreenHeader(
                title = "Name busy days",
                subtitle = "These days have 11 or more photos.",
                onBack = onBack,
            )
        },
        bottomBar = {
            StickyActionBar {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Button(
                        shapes = ButtonDefaults.shapes(),
                        onClick = { onNext(names.toMap()) },
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text("Next: review plan") }
                    TextButton(
                        shapes = ButtonDefaults.shapes(),
                        onClick = onSkipNames,
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text("Skip names") }
                }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                "A name is optional.",
                style = MaterialTheme.typography.bodyLarge,
                modifier = Modifier.semantics { heading() },
            )
            if (busyDays.isEmpty()) {
                Text("No busy days need a name.", style = MaterialTheme.typography.bodyLarge)
            }
            busyDays.forEach { day ->
                Surface(
                    color = MaterialTheme.colorScheme.surfaceVariant,
                    shape = MaterialTheme.shapes.medium,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text(
                            "${day.date} · ${day.photoCount} photos",
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            "Preview: ${day.folderPreview}${names[day.date]?.let { " $it" }.orEmpty()}",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        OutlinedTextField(
                            value = names[day.date].orEmpty(),
                            onValueChange = { names[day.date] = it },
                            label = { Text("Day name") },
                            placeholder = { Text("Office party") },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
            }
        }
    }
}
