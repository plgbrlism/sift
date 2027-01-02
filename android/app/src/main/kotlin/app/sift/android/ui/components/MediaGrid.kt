@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items as gridItems
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AudioFile
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.FolderZip
import androidx.compose.material.icons.rounded.InsertDriveFile
import androidx.compose.material.icons.rounded.PictureAsPdf
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import app.sift.android.ui.model.PlanAction
import app.sift.android.ui.model.PlanItemUi
import java.io.File

private val videoExts = setOf("mp4", "mov", "mkv", "webm", "m4v", "avi", "3gp")

fun isVideoItem(item: PlanItemUi): Boolean =
    item.kind.equals("video", ignoreCase = true) || item.extension.lowercase() in videoExts

private fun isImageItem(item: PlanItemUi): Boolean =
    item.kind.equals("image", ignoreCase = true) && !isVideoItem(item)

private fun fileIcon(ext: String): ImageVector = when (ext.lowercase()) {
    "pdf" -> Icons.Rounded.PictureAsPdf
    "zip", "gz", "tar", "7z", "rar", "apk" -> Icons.Rounded.FolderZip
    "mp3", "wav", "flac", "ogg", "m4a", "opus" -> Icons.Rounded.AudioFile
    "txt", "md", "json", "xml", "csv", "log" -> Icons.Rounded.Description
    else -> Icons.Rounded.InsertDriveFile
}

@Composable
fun MediaGrid(
    items: List<PlanItemUi>,
    libraryRoot: String,
    editMode: Boolean,
    onRequestEdit: (PlanItemUi) -> Unit,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(0.dp),
    header: (@Composable () -> Unit)? = null,
    footer: (@Composable () -> Unit)? = null,
) {
    var preview by remember(items) { mutableStateOf<PlanItemUi?>(null) }
    LazyVerticalGrid(
        columns = GridCells.Adaptive(minSize = 84.dp),
        modifier = modifier.fillMaxWidth(),
        contentPadding = contentPadding,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        if (header != null) {
            item(
                key = "media-grid-header",
                span = { GridItemSpan(maxLineSpan) },
                contentType = "header",
            ) {
                header()
            }
        }
        gridItems(
            items = items,
            key = { "tile-${it.id}" },
            contentType = { if (isVideoItem(it)) "video" else "media" },
        ) { item ->
            MediaTile(
                item = item,
                libraryRoot = libraryRoot,
                onClick = { preview = item },
                modifier = Modifier.aspectRatio(1f),
            )
        }
        if (footer != null) {
            item(
                key = "media-grid-footer",
                span = { GridItemSpan(maxLineSpan) },
                contentType = "footer",
            ) {
                footer()
            }
        }
    }
    MediaPreviewHost(
        preview = preview,
        items = items,
        libraryRoot = libraryRoot,
        editMode = editMode,
        onRequestEdit = onRequestEdit,
        onDismiss = { preview = null },
    )
}

@Composable
fun MediaPreviewHost(
    preview: PlanItemUi?,
    items: List<PlanItemUi>,
    libraryRoot: String,
    editMode: Boolean,
    onRequestEdit: (PlanItemUi) -> Unit,
    onDismiss: () -> Unit,
) {
    preview?.let { item ->
        val current = items.firstOrNull { it.id == item.id } ?: item
        MediaPreviewDialog(
            item = current,
            libraryRoot = libraryRoot,
            editMode = editMode,
            onRequestEdit = {
                onDismiss()
                onRequestEdit(current)
            },
            onDismiss = onDismiss,
        )
    }
}

@Composable
fun MediaTile(
    item: PlanItemUi,
    libraryRoot: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val video = isVideoItem(item)
    val image = isImageItem(item)
    Box(
        modifier = modifier
            .testTag("media-tile-${item.id}")
            .clip(RoundedCornerShape(4.dp))
            .background(MaterialTheme.colorScheme.surfaceContainerHigh)
            .clickable(onClick = onClick),
    ) {
        when {
            image || video -> MediaThumbnail(
                path = item.sourcePath,
                libraryRoot = libraryRoot,
                modifier = Modifier.fillMaxSize(),
                contentDescription = item.name,
            )
            else -> Column(
                modifier = Modifier.fillMaxSize().padding(8.dp),
                verticalArrangement = Arrangement.Center,
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Icon(
                    fileIcon(item.extension),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(28.dp),
                )
                if (item.extension.isNotBlank()) {
                    Text(
                        item.extension.uppercase(),
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        modifier = Modifier.padding(top = 4.dp),
                    )
                }
            }
        }
        if (video) {
            Surface(
                modifier = Modifier.align(Alignment.TopEnd).padding(5.dp).size(24.dp),
                shape = CircleShape,
                color = Color.Black.copy(alpha = 0.64f),
                contentColor = Color.White,
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Icon(Icons.Rounded.PlayArrow, contentDescription = "Video", modifier = Modifier.size(16.dp))
                }
            }
        }
        if (item.action == PlanAction.Exclude || item.action == PlanAction.Blocked) {
            Surface(
                modifier = Modifier.align(Alignment.BottomStart).padding(4.dp),
                shape = CircleShape,
                color = if (item.action == PlanAction.Blocked) {
                    MaterialTheme.colorScheme.errorContainer
                } else {
                    MaterialTheme.colorScheme.secondaryContainer
                },
            ) {
                Text(
                    if (item.action == PlanAction.Blocked) "Blocked" else "Excluded",
                    style = MaterialTheme.typography.labelSmall,
                    modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
                )
            }
        }
    }
}

@Composable
fun MediaPreviewDialog(
    item: PlanItemUi,
    libraryRoot: String,
    editMode: Boolean,
    onRequestEdit: (PlanItemUi) -> Unit,
    onDismiss: () -> Unit,
) {
    val video = isVideoItem(item)
    val image = isImageItem(item)
    val actionable = editMode && item.action != PlanAction.Blocked &&
        item.action != PlanAction.Skip && item.action != PlanAction.InPlace
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(
            modifier = Modifier.fillMaxSize(),
            color = MaterialTheme.colorScheme.surface,
        ) {
            Column(Modifier.fillMaxSize()) {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconButton(
                        shapes = IconButtonDefaults.shapes(),
                        onClick = onDismiss,
                    ) {
                        Icon(Icons.Rounded.Close, contentDescription = "Close preview")
                    }
                    Text(
                        item.name,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                }
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .background(MaterialTheme.colorScheme.surfaceContainerLowest),
                    contentAlignment = Alignment.Center,
                ) {
                    when {
                        image || video -> MediaThumbnail(
                            path = item.sourcePath,
                            libraryRoot = libraryRoot,
                            modifier = Modifier.fillMaxWidth().aspectRatio(1f),
                            contentDescription = item.name,
                            contentScale = ContentScale.Fit,
                        )
                        else -> Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            Icon(
                                fileIcon(item.extension),
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(96.dp),
                            )
                            Text(
                                item.extension.uppercase().ifBlank { "FILE" },
                                style = MaterialTheme.typography.headlineSmall,
                                modifier = Modifier.padding(top = 12.dp),
                            )
                        }
                    }
                }
                Column(
                    modifier = Modifier.fillMaxWidth().padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(item.name, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold)
                    Text(
                        "${displayDestination(item.currentFolder)} → ${displayDestination(item.newFolder)}",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Text(
                        item.capture,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    if (video) {
                        Text("Video", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
                    }
                    OpenWithButton(
                        path = item.sourcePath,
                        libraryRoot = libraryRoot,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    if (actionable) {
                        if (item.action == PlanAction.Exclude) {
                            Button(
                                shapes = ButtonDefaults.shapes(),
                                onClick = { onRequestEdit(item) },
                                modifier = Modifier.fillMaxWidth(),
                            ) { Text("Include") }
                        } else {
                            OutlinedButton(
                                shapes = ButtonDefaults.shapes(),
                                onClick = { onRequestEdit(item) },
                                modifier = Modifier.fillMaxWidth(),
                            ) { Text("Exclude") }
                        }
                    }
                }
            }
        }
    }
}
