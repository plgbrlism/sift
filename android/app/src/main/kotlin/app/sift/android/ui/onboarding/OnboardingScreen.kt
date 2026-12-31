@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.onboarding

import android.os.Environment
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.PlanGroupRow
import app.sift.android.ui.model.PlanGroupUi
import java.io.File

private val sampleFolders = listOf(
    PlanGroupUi("s-1", "December 2026 · Week 1", "Sift/Dates/2026-12/week-1", "5 photos"),
    PlanGroupUi("s-2", "December 2026 · Week 2", "Sift/Dates/2026-12/week-2", "4 photos"),
    PlanGroupUi("s-3", "Undated", "Sift/Dates/Undated", "3 photos"),
)

private fun shortcutFolder(name: String): File {
    val root = Environment.getExternalStorageDirectory()
    return when (name) {
        "Camera" -> File(root, "DCIM/Camera")
        "Pictures" -> File(root, "Pictures")
        "Screenshots" -> File(root, "Pictures/Screenshots")
        "Download" -> File(root, "Download")
        "Phone storage" -> root
        else -> root
    }
}

@Composable
fun OnboardingScreen(
    hasFileAccess: Boolean,
    selectedPath: String?,
    onSelectPath: (String) -> Unit,
    onOpenSettings: () -> Unit,
    onRetryAccess: () -> Unit,
    onComplete: (String) -> Unit,
    onSkip: () -> Unit,
    startStep: Int = 0,
) {
    var step by remember { mutableIntStateOf(startStep.coerceIn(0, 3)) }
    var browsing by remember { mutableStateOf(false) }
    val root = remember { Environment.getExternalStorageDirectory() }
    val selectedFile = selectedPath?.let { File(it) }

    if (browsing) {
        FolderBrowserScreen(
            root = root,
            start = selectedFile ?: root,
            onBack = { browsing = false },
            onSelect = {
                onSelectPath(it.absolutePath)
                browsing = false
            },
        )
        return
    }

    Scaffold(
        bottomBar = {
            Surface(tonalElevation = 2.dp) {
                Column(
                    Modifier.navigationBarsPadding().padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (step == 2 && !hasFileAccess) {
                        OutlinedButton(shapes = ButtonDefaults.shapes(), onClick = onRetryAccess, modifier = Modifier.fillMaxWidth()) { Text("Retry") }
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        if (step > 0) {
                            OutlinedButton(shapes = ButtonDefaults.shapes(), onClick = { step-- }, modifier = Modifier.weight(1f)) { Text("Back") }
                        }
                        when (step) {
                            0 -> {
                                TextButton(shapes = ButtonDefaults.shapes(), onClick = { onSkip(); step = 2 }, modifier = Modifier.weight(1f)) { Text("Skip") }
                                Button(shapes = ButtonDefaults.shapes(), onClick = { step = 1 }, modifier = Modifier.weight(1f)) { Text("Get started") }
                            }
                            1 -> Button(shapes = ButtonDefaults.shapes(), onClick = { step = 2 }, modifier = Modifier.weight(1f)) { Text("Next") }
                            2 -> {
                                if (hasFileAccess) {
                                    Button(shapes = ButtonDefaults.shapes(), onClick = { step = 3 }, modifier = Modifier.weight(1f)) { Text("Continue") }
                                } else {
                                    Button(shapes = ButtonDefaults.shapes(), onClick = onOpenSettings, modifier = Modifier.weight(1f)) { Text("Open settings") }
                                }
                            }
                            else -> Button(shapes = ButtonDefaults.shapes(),
                                onClick = { selectedPath?.let(onComplete) },
                                enabled = selectedPath != null,
                                modifier = Modifier.weight(2f),
                            ) { Text("Use this folder") }
                        }
                    }
                }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .padding(padding)
                .verticalScroll(rememberScrollState())
                .padding(24.dp),
        ) {
            Text("Step ${step + 1} of 4", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
            Spacer(Modifier.height(12.dp))
            when (step) {
                0 -> {
                    Text("Sort your photos into dated folders.", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.SemiBold, modifier = Modifier.semantics { heading() })
                    Spacer(Modifier.height(12.dp))
                    Text("See every move before it happens. Undo any sort.", style = MaterialTheme.typography.bodyLarge)
                    Spacer(Modifier.height(24.dp))
                    Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.primaryContainer)) {
                        Column(Modifier.padding(20.dp)) {
                            Text("12 photos", style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.SemiBold)
                            Text("3 folder cards", style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                    Spacer(Modifier.height(12.dp))
                    sampleFolders.forEach { group ->
                        PlanGroupRow(group = group, selected = false, onClick = {})
                        Spacer(Modifier.height(8.dp))
                    }
                }
                1 -> {
                    Text("How apply works", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.SemiBold, modifier = Modifier.semantics { heading() })
                    Spacer(Modifier.height(20.dp))
                    StepRow("1", "Review the plan.", "Check folder names and move counts.")
                    StepRow("2", "Apply the plan.", "sift moves the files and writes a record.")
                    StepRow("3", "Undo if needed.", "The History tab can reverse the sort.")
                    Spacer(Modifier.height(20.dp))
                    Text("A preview never moves files. One by one is different: each tap moves one file.", style = MaterialTheme.typography.bodyLarge)
                }
                2 -> {
                    Text("sift needs access to move your files.", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.SemiBold, modifier = Modifier.semantics { heading() })
                    Spacer(Modifier.height(16.dp))
                    Bullet("sift reads photo metadata and file names to make the plan.")
                    Bullet("sift moves files only when you tap Apply.")
                    Bullet("sift does not overwrite files. Sorting does not delete files.")
                    Bullet("sift keeps sorting and undo records in the library folder.")
                    Spacer(Modifier.height(16.dp))
                    Text("Android calls this permission \"Allow access to manage all files\". sift asks for it before you choose a library.", style = MaterialTheme.typography.bodyLarge)
                    Spacer(Modifier.height(16.dp))
                    Text(
                        if (hasFileAccess) "File access is granted." else "File access is not granted yet.",
                        style = MaterialTheme.typography.titleMedium,
                        color = if (hasFileAccess) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.error,
                    )
                }
                else -> {
                    Text("Choose a library folder.", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.SemiBold, modifier = Modifier.semantics { heading() })
                    Spacer(Modifier.height(12.dp))
                    Text("sift puts sorted folders in Sift/ inside this folder. Plan and undo records stay with the library. You can open the same library with the sift CLI.", style = MaterialTheme.typography.bodyLarge)
                    Spacer(Modifier.height(20.dp))
                    listOf("Camera", "Pictures", "Screenshots", "Download", "Phone storage", "Other folder").forEach { shortcut ->
                        val target = if (shortcut == "Other folder") null else shortcutFolder(shortcut)
                        val selected = target != null && selectedPath == target.absolutePath
                        Card(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable(role = Role.Button) {
                                    if (target != null) onSelectPath(target.absolutePath) else browsing = true
                                }
                                .padding(vertical = 4.dp),
                            colors = CardDefaults.cardColors(
                                containerColor = if (selected) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.surfaceVariant,
                            ),
                        ) {
                            Text(
                                text = (if (selected) "Selected · " else "") + shortcut,
                                modifier = Modifier.padding(16.dp),
                                style = MaterialTheme.typography.titleMedium,
                            )
                        }
                    }
                    selectedPath?.let {
                        Spacer(Modifier.height(12.dp))
                        Text("Library: $it", style = MaterialTheme.typography.bodyMedium)
                        if (File(it).absolutePath == root.absolutePath) {
                            Text(
                                "This library contains many files and system folders. A smaller folder is faster.",
                                style = MaterialTheme.typography.bodyMedium,
                                color = MaterialTheme.colorScheme.error,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun StepRow(number: String, title: String, body: String) {
    Row(Modifier.padding(vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Surface(color = MaterialTheme.colorScheme.primary, contentColor = MaterialTheme.colorScheme.onPrimary, shape = MaterialTheme.shapes.large) {
            Text(number, modifier = Modifier.padding(12.dp), style = MaterialTheme.typography.titleLarge)
        }
        Column {
            Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Text(body, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

@Composable
private fun Bullet(text: String) {
    Row(Modifier.padding(vertical = 5.dp)) {
        Text("•", modifier = Modifier.padding(end = 10.dp), style = MaterialTheme.typography.bodyLarge)
        Text(text, style = MaterialTheme.typography.bodyLarge)
    }
}
