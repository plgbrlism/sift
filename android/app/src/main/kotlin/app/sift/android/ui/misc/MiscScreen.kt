@file:OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.misc

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.FolderDelete
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.model.EmptyDirsUi

@Composable
fun MiscScreen(
    trashCount: Int,
    emptyDirs: EmptyDirsUi,
    onDuplicates: () -> Unit,
    onTrash: () -> Unit,
    onCleanEmptyFolders: () -> Unit,
) {
    var confirmEmptyDirs by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        ScreenHeader(title = "Misc", subtitle = "Duplicates, Trash, and cleanup")
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth().height(IntrinsicSize.Max),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                MiscCard(
                    icon = Icons.Rounded.ContentCopy,
                    title = "Duplicates",
                    detail = "Find copies and near matches.",
                    onClick = onDuplicates,
                    modifier = Modifier.weight(1.3f).fillMaxHeight(),
                )
                MiscCard(
                    icon = Icons.Rounded.Delete,
                    title = "Trash",
                    detail = if (trashCount > 0) "$trashCount items" else "Empty",
                    onClick = onTrash,
                    modifier = Modifier.weight(0.7f).fillMaxHeight(),
                )
            }
            val emptyLabel = if (emptyDirs.count > 0) {
                "${emptyDirs.count} empty folders"
            } else {
                "None"
            }
            MiscCard(
                icon = Icons.Rounded.FolderDelete,
                title = "Empty folders",
                detail = emptyLabel,
                onClick = {
                    if (emptyDirs.count > 0) confirmEmptyDirs = true
                },
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
    if (confirmEmptyDirs) {
        AlertDialog(
            onDismissRequest = { confirmEmptyDirs = false },
            title = { Text("Remove empty folders?") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(
                        "Removes ${emptyDirs.count} empty folders. Files are not touched.",
                        style = MaterialTheme.typography.bodyMedium,
                    )
                    emptyDirs.dirs.take(8).forEach { dir ->
                        Text(dir, style = MaterialTheme.typography.bodySmall)
                    }
                    if (emptyDirs.count > 8) {
                        Text(
                            "...and ${emptyDirs.count - 8} more",
                            style = MaterialTheme.typography.bodySmall,
                        )
                    }
                }
            },
            confirmButton = {
                Button(
                    shapes = ButtonDefaults.shapes(),
                    onClick = {
                        confirmEmptyDirs = false
                        onCleanEmptyFolders()
                    },
                ) { Text("Remove ${emptyDirs.count} folders") }
            },
            dismissButton = {
                TextButton(
                    shapes = ButtonDefaults.shapes(),
                    onClick = { confirmEmptyDirs = false },
                ) { Text("Cancel") }
            },
        )
    }
}

@Composable
private fun MiscCard(
    icon: ImageVector,
    title: String,
    detail: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Card(
        modifier = modifier.clickable(role = Role.Button, onClick = onClick),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
        shape = MaterialTheme.shapes.large,
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Icon(
                icon,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.align(Alignment.Start),
            )
            Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            Text(
                detail,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
