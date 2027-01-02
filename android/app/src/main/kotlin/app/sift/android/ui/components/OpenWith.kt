package app.sift.android.ui.components

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.webkit.MimeTypeMap
import android.widget.Toast
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.FileProvider
import java.io.File

fun openWithIntent(context: Context, file: File, libraryRoot: String = ""): Intent {
    val actual = File(file.path).takeIf { it.isFile }
        ?: File(libraryRoot, file.path).takeIf { it.isFile }
        ?: error("File not found")
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", actual)
    val extension = actual.extension.lowercase()
    val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension) ?: "*/*"
    val intent = Intent(Intent.ACTION_VIEW).apply {
        setDataAndType(uri, mime)
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        clipData = ClipData.newRawUri(actual.name, uri)
    }
    return Intent.createChooser(intent, "Open with")
}

fun openFileWith(context: Context, file: File, libraryRoot: String = "") {
    context.startActivity(openWithIntent(context, file, libraryRoot))
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun OpenWithButton(
    path: String,
    libraryRoot: String,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val file = remember(path, libraryRoot) {
        File(path).takeIf { it.isAbsolute } ?: File(libraryRoot, path)
    }
    OutlinedButton(
        shapes = ButtonDefaults.shapes(),
        onClick = {
            runCatching { openFileWith(context, file, libraryRoot) }
                .onFailure { Toast.makeText(context, "No app can open this file", Toast.LENGTH_SHORT).show() }
        },
        modifier = modifier.fillMaxWidth(),
    ) {
        Text("Open with")
    }
}
