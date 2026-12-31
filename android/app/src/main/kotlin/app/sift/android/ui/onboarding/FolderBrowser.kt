@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.onboarding

import androidx.compose.foundation.clickable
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
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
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
    var current by remember(start.absolutePath) { mutableStateOf(if (start.isDirectory) start else root) }
    val children = remember(current.absolutePath) {
        current.listFiles()
            ?.filter { it.isDirectory && !it.name.startsWith(".") }
            ?.sortedBy { it.name.lowercase() }
            ?: emptyList()
    }
    Scaffold(
        topBar = { ScreenHeader(title = "Choose folder", subtitle = current.absolutePath, onBack = onBack) },
        bottomBar = {
            StickyActionBar {
                Button(shapes = ButtonDefaults.shapes(), onClick = { onSelect(current) }, modifier = Modifier.fillMaxWidth()) {
                    Text("Use this folder")
                }
            }
        },
    ) { padding ->
        Column(Modifier.padding(padding).fillMaxSize()) {
            OutlinedButton(
                shapes = ButtonDefaults.shapes(),
                onClick = { current = current.parentFile ?: current },
                enabled = current.absolutePath != root.absolutePath,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
            ) { Text("Up") }
            LazyColumn(
                modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                items(children, key = { it.absolutePath }) { dir ->
                    Surface(
                        modifier = Modifier.fillMaxWidth().clickable { current = dir },
                        color = MaterialTheme.colorScheme.surfaceVariant,
                        shape = MaterialTheme.shapes.medium,
                    ) {
                        Text(
                            dir.name,
                            modifier = Modifier.padding(16.dp),
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
            }
        }
    }
}
