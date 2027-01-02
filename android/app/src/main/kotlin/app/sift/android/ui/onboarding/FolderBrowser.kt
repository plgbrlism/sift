@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.onboarding

import android.os.Environment
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items as gridItems
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ArrowUpward
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.GridView
import androidx.compose.material.icons.rounded.Sort
import androidx.compose.material.icons.rounded.ViewList
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenuGroup
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.DropdownMenuPopup
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.sift.android.ui.components.ScreenHeader
import app.sift.android.ui.components.StickyActionBar
import java.io.File

@Composable
fun FolderBrowserScreen(
    root: File,
    start: File,
    onBack: () -> Unit,
    onSelect: (File) -> Unit,
) {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("sift", android.content.Context.MODE_PRIVATE) }
    var current by remember(start.absolutePath) { mutableStateOf(if (start.isDirectory) start else root) }
    var gridView by remember { mutableStateOf(prefs.getBoolean("folder_view_grid", false)) }
    var sortMenu by remember { mutableStateOf(false) }
    val verdict = FolderGuard.evaluate(
        current,
        root,
        listOf(context.filesDir, context.cacheDir, context.noBackupFilesDir),
    )
    val children = remember(current.absolutePath) {
        current.listFiles()
            ?.filter { it.isDirectory && !it.name.startsWith(".") }
            ?.sortedBy { it.name.lowercase() }
            ?: emptyList()
    }
    var confirmRoot by remember { mutableStateOf(false) }
    val choose = {
        if (verdict.isVolumeRoot) confirmRoot = true else onSelect(current)
    }
    if (confirmRoot) {
        val fallback = File(root, "DCIM/Camera")
        AlertDialog(
            onDismissRequest = { confirmRoot = false },
            title = { Text("Scan whole storage?") },
            text = {
                Text(
                    "sift scans every folder in this storage. " +
                        "Sorted files go into year and month folders here.",
                )
            },
            confirmButton = {
                Button(shapes = ButtonDefaults.shapes(), onClick = {
                    confirmRoot = false
                    onSelect(current)
                }) { Text("Scan whole storage") }
            },
            dismissButton = {
                if (fallback.isDirectory) {
                    TextButton(shapes = ButtonDefaults.shapes(), onClick = {
                        confirmRoot = false
                        onSelect(fallback)
                    }) { Text("Use DCIM/Camera instead") }
                }
            },
        )
    }
    Scaffold(
        topBar = {
            ScreenHeader(
                title = "Choose folder",
                subtitle = current.absolutePath,
                onBack = onBack,
                actions = {
                    IconButton(
                        shapes = IconButtonDefaults.shapes(),
                        onClick = { current = current.parentFile ?: current },
                        enabled = current.absolutePath != root.absolutePath,
                    ) {
                        Icon(Icons.Rounded.ArrowUpward, contentDescription = "Up")
                    }
                    Box {
                        IconButton(
                            shapes = IconButtonDefaults.shapes(),
                            onClick = { sortMenu = true },
                        ) {
                            Icon(Icons.Rounded.Sort, contentDescription = "Change layout")
                        }
                        DropdownMenuPopup(
                            expanded = sortMenu,
                            onDismissRequest = { sortMenu = false },
                        ) {
                        DropdownMenuGroup(shapes = MenuDefaults.groupShapes()) {
                            DropdownMenuItem(
                                text = { Text("List") },
                                leadingIcon = {
                                    Icon(Icons.Rounded.ViewList, contentDescription = null)
                                },
                                shape = MenuDefaults.leadingItemShape,
                                onClick = {
                                    gridView = false
                                    prefs.edit().putBoolean("folder_view_grid", false).apply()
                                    sortMenu = false
                                },
                            )
                            DropdownMenuItem(
                                text = { Text("Grid") },
                                leadingIcon = {
                                    Icon(Icons.Rounded.GridView, contentDescription = null)
                                },
                                shape = MenuDefaults.trailingItemShape,
                                onClick = {
                                    gridView = true
                                    prefs.edit().putBoolean("folder_view_grid", true).apply()
                                    sortMenu = false
                                },
                            )
                        }
                    }
                    }
                },
            )
        },
        bottomBar = {
            StickyActionBar {
                Button(
                    shapes = ButtonDefaults.shapes(),
                    enabled = verdict.blocked == null,
                    onClick = choose,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        when {
                            verdict.existingLibrary -> "Open existing"
                            current == root -> "Scan whole storage"
                            else -> "Select this folder"
                        },
                    )
                }
            }
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            if (verdict.blocked != null) {
                Text(
                    verdict.blocked,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                )
            } else if (verdict.warning != null) {
                Surface(
                    color = MaterialTheme.colorScheme.secondaryContainer,
                    shape = MaterialTheme.shapes.medium,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                ) {
                    Text(verdict.warning, modifier = Modifier.padding(12.dp))
                }
            }
            if (gridView) {
                LazyVerticalGrid(
                    columns = GridCells.Fixed(2),
                    modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    gridItems(children, key = { it.absolutePath }) { dir ->
                        FolderTile(
                            name = dir.name,
                            grid = true,
                            onClick = { current = dir },
                        )
                    }
                }
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    items(children, key = { it.absolutePath }) { dir ->
                        FolderTile(
                            name = dir.name,
                            grid = false,
                            onClick = { current = dir },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun FolderTile(
    name: String,
    grid: Boolean,
    onClick: () -> Unit,
) {
    Surface(
        modifier = Modifier.fillMaxWidth().clickable(onClick = onClick),
        color = MaterialTheme.colorScheme.surfaceVariant,
        shape = MaterialTheme.shapes.medium,
    ) {
        if (grid) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                horizontalAlignment = Alignment.Start,
            ) {
                Icon(
                    Icons.Rounded.Folder,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                )
                Text(
                    name,
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        } else {
            Row(
                modifier = Modifier.padding(14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Icon(
                    Icons.Rounded.Folder,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                )
                Text(
                    name,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
