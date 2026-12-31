@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.history

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.PlanItemRow
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.StickyActionBar
import app.sift.android.ui.components.WarningCard
import app.sift.android.ui.model.UndoPlanUi

@Composable
fun UndoPlanScreen(
    plan: UndoPlanUi,
    result: String?,
    onBack: () -> Unit,
    onApply: () -> Unit,
    onOpenBlocker: (String) -> Unit,
    onDone: () -> Unit,
) {
    if (result != null) {
        Scaffold(
            topBar = { ScreenHeader(title = "Result", onBack = onBack) },
            bottomBar = {
                StickyActionBar {
                    Button(shapes = ButtonDefaults.shapes(), onClick = onDone, modifier = Modifier.fillMaxWidth()) { Text("Done") }
                }
            },
        ) { padding ->
            Column(Modifier.padding(padding).padding(24.dp)) {
                Text(result, style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.SemiBold)
            }
        }
        return
    }

    val blocked = plan.blockers.isNotEmpty() || plan.conflicts.isNotEmpty()
    Scaffold(
        topBar = { ScreenHeader(title = plan.title, onBack = onBack) },
        bottomBar = {
            StickyActionBar {
                if (plan.blockers.any { it.operationId.isNotEmpty() }) {
                    Button(
                        shapes = ButtonDefaults.shapes(),
                        onClick = { onOpenBlocker(plan.blockers.first { it.operationId.isNotEmpty() }.operationId) },
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text("Go to newer sort") }
                } else {
                    Button(
                        shapes = ButtonDefaults.shapes(),
                        onClick = onApply,
                        enabled = plan.moveCount > 0 && !blocked,
                        modifier = Modifier.fillMaxWidth(),
                    ) { Text(plan.applyLabel) }
                }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(plan.summary, style = MaterialTheme.typography.bodyLarge)
            if (plan.blockers.isNotEmpty()) {
                plan.blockers.forEach { blocker ->
                    Surface(
                        color = MaterialTheme.colorScheme.errorContainer,
                        contentColor = MaterialTheme.colorScheme.onErrorContainer,
                        shape = MaterialTheme.shapes.medium,
                    ) {
                        Column(Modifier.padding(16.dp)) {
                            Text(blocker.label, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
                            Text(blocker.detail, style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                }
            }
            if (plan.conflicts.isNotEmpty()) {
                WarningCard("Undo needs attention. ${plan.conflicts.size} files cannot be restored safely.")
                Text(
                    "A newer file or folder occupies an original path. Undo stays blocked until the conflict is resolved outside sift. sift does not overwrite files.",
                    style = MaterialTheme.typography.bodyMedium,
                )
                plan.conflicts.forEach { conflict ->
                    Surface(
                        color = MaterialTheme.colorScheme.surfaceVariant,
                        shape = MaterialTheme.shapes.medium,
                    ) {
                        Column(Modifier.padding(16.dp)) {
                            Text(
                                "${conflict.itemName} → ${conflict.originalFolder}",
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text("Kept in place. Needs attention.", style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                }
            }
            if (plan.items.isNotEmpty()) {
                Text(
                    "Files in this plan",
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.semantics { heading() },
                )
                plan.items.forEach { item -> PlanItemRow(item) }
            }
        }
    }
}
