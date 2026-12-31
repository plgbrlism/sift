@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.duplicates

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.StickyActionBar
import app.sift.android.ui.model.CleanResultUi

@Composable
fun DuplicateCleanResultScreen(
    result: CleanResultUi,
    onUndoClean: () -> Unit,
    onOpenTrash: () -> Unit,
    onDone: () -> Unit,
) {
    Scaffold(
        topBar = { ScreenHeader(title = "Clean result", onBack = onDone) },
        bottomBar = {
            StickyActionBar {
                Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(shapes = ButtonDefaults.shapes(), onClick = onUndoClean, modifier = Modifier.fillMaxWidth()) { Text("Undo clean") }
                    OutlinedButton(shapes = ButtonDefaults.shapes(), onClick = onOpenTrash, modifier = Modifier.fillMaxWidth()) { Text("Open Trash") }
                    TextButton(shapes = ButtonDefaults.shapes(), onClick = onDone, modifier = Modifier.fillMaxWidth()) { Text("Done") }
                }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier.padding(padding).fillMaxSize().padding(24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(
                "Moved ${result.copiesMoved} ${if (result.copiesMoved == 1) "copy" else "copies"} to Trash.",
                style = MaterialTheme.typography.headlineMedium,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                "Trash now has ${result.trashCount} ${if (result.trashCount == 1) "item" else "items"}.",
                style = MaterialTheme.typography.bodyLarge,
            )
            Text(
                "Undo clean restores these copies from Trash. Empty Trash is the only action that permanently removes them.",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
