@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.model

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
fun SmartGroupsScreen(
    groups: List<SmartGroupUi>,
    message: String?,
    busy: Boolean,
    onIndex: () -> Unit,
    onMaterialize: (SmartGroupUi, Boolean) -> Unit,
    onBack: () -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        app.sift.android.ui.components.ScreenHeader(title = "Smart groups", onBack = onBack)
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("Groups are virtual. Nothing moves unless you create a materialization plan.", style = MaterialTheme.typography.bodyMedium)
            message?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            Button(shapes = ButtonDefaults.shapes(), onClick = onIndex, enabled = !busy, modifier = Modifier.fillMaxWidth()) {
                Text(if (busy) "Indexing local photos" else "Index local photos")
            }
        }
        LazyColumn(
            modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            items(groups, key = { it.id }) { group ->
                Surface(color = MaterialTheme.colorScheme.surfaceVariant, shape = MaterialTheme.shapes.medium, modifier = Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(group.label, style = MaterialTheme.typography.titleMedium)
                        Text("${group.paths.size} photos", style = MaterialTheme.typography.bodySmall)
                        group.paths.take(4).forEach { Text(it, style = MaterialTheme.typography.bodySmall) }
                        androidx.compose.foundation.layout.Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Button(shapes = ButtonDefaults.shapes(), onClick = { onMaterialize(group, true) }, modifier = Modifier.weight(1f)) {
                                Text("Copy into library")
                            }
                            Button(shapes = ButtonDefaults.shapes(), onClick = { onMaterialize(group, false) }, modifier = Modifier.weight(1f)) {
                                Text("Link into library")
                            }
                        }
                    }
                }
            }
        }
    }
}
