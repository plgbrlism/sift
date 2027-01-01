@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.onboarding

import android.os.Environment
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import java.io.File

private data class RecommendedFolder(val name: String, val file: File)

private fun recommended(root: File) = listOf(
    RecommendedFolder("Camera", File(root, "DCIM/Camera")),
    RecommendedFolder("Pictures", File(root, "Pictures")),
    RecommendedFolder("Screenshots", File(root, "Pictures/Screenshots")),
    RecommendedFolder("Download", File(root, "Download")),
)

private val mediaExtensions = setOf(
    "jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif",
    "mp4", "mov", "m4v", "mkv", "webm",
)

private fun mediaCount(folder: File): Int = runCatching {
    folder.walkTopDown()
        .maxDepth(4)
        .count { it.isFile && it.extension.lowercase() in mediaExtensions }
}.getOrDefault(0)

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
    val context = LocalContext.current
    val root = remember { Environment.getExternalStorageDirectory() }
    var browsing by remember { mutableStateOf(false) }
    var awaitingAccess by remember { mutableStateOf(false) }
    var counts by remember { mutableStateOf<Map<String, Int>>(emptyMap()) }
    val candidates = remember { recommended(root) }

    LaunchedEffect(hasFileAccess) {
        if (awaitingAccess && hasFileAccess) {
            awaitingAccess = false
            browsing = true
        }
    }
    LaunchedEffect(browsing, hasFileAccess) {
        if (browsing && hasFileAccess) {
            counts = candidates.associate { it.name to mediaCount(it.file) }
        }
    }
    if (browsing) {
        FolderBrowserScreen(
            root = root,
            start = root,
            onBack = { browsing = false },
            onSelect = { onComplete(it.absolutePath) },
        )
        return
    }

    Scaffold { padding ->
        Column(
            modifier = Modifier.padding(padding).padding(24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(
                "Sort your files into folders. Preview every move. Undo anytime.",
                style = MaterialTheme.typography.headlineLarge,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                "sift needs file access to read and move files. Android calls this “Allow access to manage all files”.",
                style = MaterialTheme.typography.bodyLarge,
            )
            Button(
                shapes = ButtonDefaults.shapes(),
                onClick = {
                    if (hasFileAccess) {
                        browsing = true
                    } else {
                        awaitingAccess = true
                        onOpenSettings()
                    }
                },
                modifier = Modifier.fillMaxWidth(),
            ) { Text("Choose folder") }

            candidates.forEach { item ->
                val verdict = remember(item.file.absolutePath) {
                    FolderGuard.evaluate(
                        item.file,
                        root,
                        listOf(context.filesDir, context.cacheDir, context.noBackupFilesDir),
                    )
                }
                Card(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable(
                            enabled = hasFileAccess && item.file.isDirectory && verdict.blocked == null,
                            role = Role.Button,
                        ) {
                            onComplete(item.file.absolutePath)
                        },
                    colors = CardDefaults.cardColors(
                        containerColor = MaterialTheme.colorScheme.surfaceVariant,
                    ),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(16.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(item.name, style = MaterialTheme.typography.titleMedium)
                        Text(
                            if (hasFileAccess) {
                                val n = counts[item.name] ?: 0
                                "Recommended · $n files"
                            } else {
                                "Recommended"
                            },
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                }
            }
            TextButton(
                shapes = ButtonDefaults.shapes(),
                onClick = {
                    if (hasFileAccess) browsing = true else {
                        awaitingAccess = true
                        onOpenSettings()
                    }
                },
            ) { Text("Choose another") }
        }
    }
}
