@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.plan

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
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
import app.sift.android.data.ApplyResult
import app.sift.android.data.ApplyUiState
import app.sift.android.ui.components.ScreenHeader

@Composable
fun ApplyScreen(
    state: ApplyUiState,
    total: Int,
    onStop: () -> Unit,
    onBack: () -> Unit,
    onUndo: (String) -> Unit,
    onDone: () -> Unit,
    onHistory: () -> Unit,
) {
    Scaffold(topBar = { ScreenHeader(title = "Apply plan", onBack = null) }) { padding ->
        Column(
            modifier = Modifier.padding(padding).padding(24.dp).fillMaxSize(),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            when (state) {
                is ApplyUiState.Running -> {
                    val progress = state.progress
                    Text(
                        if (progress.total > 0) "Moving files" else "Checking files",
                        style = MaterialTheme.typography.headlineMedium,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.semantics { heading() },
                    )
                    if (progress.total > 0) {
                        LinearProgressIndicator(
                            progress = { (progress.done.toFloat() / progress.total).coerceIn(0f, 1f) },
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Text("${progress.done} of ${progress.total} files")
                    } else {
                        LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
                    }
                    Text("You can leave the app or turn off the screen. The job continues.", style = MaterialTheme.typography.bodyLarge)
                    OutlinedButton(
                        shapes = ButtonDefaults.shapes(),
                        onClick = onStop,
                        enabled = !progress.stopping,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(if (progress.stopping) "Stopping after this file..." else "Stop after this file")
                    }
                }
                is ApplyUiState.Done -> ApplyResultBody(state.result, total, onUndo, onDone, onHistory, onBack)
                is ApplyUiState.Failed -> {
                    Text(
                        "Apply stopped",
                        style = MaterialTheme.typography.headlineMedium,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(state.message, style = MaterialTheme.typography.bodyLarge)
                    Text("Files changed since this plan. Refresh the plan.", style = MaterialTheme.typography.bodyLarge)
                    Button(shapes = ButtonDefaults.shapes(), onClick = onBack, modifier = Modifier.fillMaxWidth()) { Text("Back to plan") }
                    TextButton(shapes = ButtonDefaults.shapes(), onClick = onHistory, modifier = Modifier.fillMaxWidth()) { Text("View history") }
                }
                ApplyUiState.Idle -> {
                    Text("Preparing apply", style = MaterialTheme.typography.headlineMedium)
                }
            }
        }
    }
}

@Composable
private fun ApplyResultBody(
    result: ApplyResult,
    total: Int,
    onUndo: (String) -> Unit,
    onDone: () -> Unit,
    onHistory: () -> Unit,
    onBack: () -> Unit,
) {
    val stopped = result.state == "stopped"
    val failed = result.state == "partial" || result.state == "failed" || result.failed > 0
    val title = when {
        stopped -> "Stopped after ${result.moved} of $total files"
        failed -> "Moved ${result.moved} of $total files"
        else -> "Moved ${result.moved} files"
    }
    Text(title, style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.SemiBold, modifier = Modifier.semantics { heading() })
    if (stopped) {
        Text("${result.moved} files moved. The rest did not move.", style = MaterialTheme.typography.bodyLarge)
    }
    if (result.failed > 0) {
        Text("${result.failed} files need attention.", style = MaterialTheme.typography.bodyLarge)
        result.errors.take(5).forEach { Text(it, style = MaterialTheme.typography.bodySmall) }
    }
    if (result.removedDirs > 0) {
        Text(
            "Removed ${result.removedDirs} empty folders.",
            style = MaterialTheme.typography.bodyLarge,
        )
    }
    val opId = result.operationId
    if (result.moved > 0 && opId != null) {
        Button(shapes = ButtonDefaults.shapes(), onClick = { onUndo(opId) }, modifier = Modifier.fillMaxWidth()) {
            Text("Undo ${result.moved} moves")
        }
    }
    if (failed) {
        Button(shapes = ButtonDefaults.shapes(), onClick = onHistory, modifier = Modifier.fillMaxWidth()) { Text("Review errors") }
        OutlinedButton(shapes = ButtonDefaults.shapes(), onClick = onBack, modifier = Modifier.fillMaxWidth()) { Text("Back to plan") }
    } else {
        Button(shapes = ButtonDefaults.shapes(), onClick = onDone, modifier = Modifier.fillMaxWidth()) { Text("Done") }
        TextButton(shapes = ButtonDefaults.shapes(), onClick = onHistory, modifier = Modifier.fillMaxWidth()) { Text("View history") }
    }
}
