package app.sift.android.ui.settings

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader

@Composable
fun SettingsScreen(library: String, path: String, onTrash: () -> Unit, onModelSetup: () -> Unit = {}, onAbout: () -> Unit = {}) {
    Column(Modifier.fillMaxSize()) {
        ScreenHeader(title = "Settings", subtitle = "sift 1.0.0")
        Column(
            modifier = Modifier
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(12.dp),
        ) {
            Info("Library", library)
            Info("Folder", path)
            Info("Storage", "Primary shared storage")
            Info("Network", "No INTERNET permission. Sorting works offline.")
            Info("Visual model", "MobileCLIP2-S2 default. Import local files only.")
            Info("License notice", "Apple Machine Learning Research Model License. Research purposes only.")
            Surface(onClick = onModelSetup, color = MaterialTheme.colorScheme.surfaceVariant, shape = MaterialTheme.shapes.medium) {
                Column(Modifier.padding(14.dp)) {
                    Text("Smart groups", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    Text("Model license, local import, and consent", style = MaterialTheme.typography.bodySmall)
                }
            }
            Surface(onClick = onAbout, color = MaterialTheme.colorScheme.surfaceVariant, shape = MaterialTheme.shapes.medium) {
                Column(Modifier.padding(14.dp)) {
                    Text("About", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    Text("Model notices and licenses", style = MaterialTheme.typography.bodySmall)
                }
            }
            Surface(
                onClick = onTrash,
                color = MaterialTheme.colorScheme.surfaceVariant,
                shape = MaterialTheme.shapes.medium,
            ) {
                Column(Modifier.padding(14.dp)) {
                    Text("Trash", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                    Text("Library tools Trash entry", style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}

@Composable
private fun Info(title: String, detail: String) {
    Surface(color = MaterialTheme.colorScheme.surfaceVariant, shape = MaterialTheme.shapes.medium) {
        Column(Modifier.padding(14.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Text(detail, style = MaterialTheme.typography.bodySmall)
        }
    }
}
