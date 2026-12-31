@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.license

import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp

enum class LicenseDocument(val title: String, val assetPath: String) {
    APPLE_MODEL(
        title = "Apple Machine Learning Research Model License",
        assetPath = "licenses/apple-amlr.txt",
    ),
    ONNX_RUNTIME_MIT(
        title = "ONNX Runtime MIT License",
        assetPath = "licenses/onnxruntime-MIT.txt",
    ),
    ONNX_RUNTIME_THIRD_PARTY(
        title = "ONNX Runtime Third-Party Notices",
        assetPath = "licenses/onnxruntime-ThirdPartyNotices.txt",
    ),
}

@Composable
fun LicenseDocumentDialog(
    document: LicenseDocument,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val text = remember(document) {
        runCatching {
            context.assets.open(document.assetPath).bufferedReader().use { it.readText() }
        }.getOrElse { "Could not load this license text." }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(document.title) },
        text = {
            SelectionContainer {
                Text(
                    text = text,
                    modifier = Modifier
                        .heightIn(max = 480.dp)
                        .verticalScroll(rememberScrollState()),
                )
            }
        },
        confirmButton = {
            TextButton(shapes = ButtonDefaults.shapes(), onClick = onDismiss) { Text("Close") }
        },
    )
}
