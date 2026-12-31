@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.about

import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.unit.dp
import app.sift.android.model.APPLE_MODEL_ATTRIBUTION
import app.sift.android.model.APPLE_MODEL_LICENSE_ID
import app.sift.android.model.APPLE_MODEL_LICENSE_NAME
import app.sift.android.model.APPLE_MODEL_MODIFICATION_NOTICE
import app.sift.android.model.APPLE_MODEL_RESEARCH_PURPOSES_NOTICE
import app.sift.android.model.MobileClip2Model
import app.sift.android.ui.license.LicenseDocument
import app.sift.android.ui.license.LicenseDocumentDialog

@Composable
fun AboutScreen(
    modifier: Modifier = Modifier,
) {
    var document by remember { mutableStateOf<LicenseDocument?>(null) }
    val uriHandler = LocalUriHandler.current

    Column(
        modifier = modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text("About sift", style = MaterialTheme.typography.headlineSmall)

        Text("Visual model", style = MaterialTheme.typography.titleLarge)
        Text(
            "sift can run MobileCLIP2 on this device for Smart groups. Model files are not included. " +
                "You import them from local storage; sift does not download them.",
        )

        ModelNoticeCard(MobileClip2Model.S2, "Default model") {
            runCatching { uriHandler.openUri(MobileClip2Model.S2.sourceUrl) }
        }
        ModelNoticeCard(MobileClip2Model.S0, "Optional model") {
            runCatching { uriHandler.openUri(MobileClip2Model.S0.sourceUrl) }
        }

        Text(
            "License: $APPLE_MODEL_LICENSE_NAME ($APPLE_MODEL_LICENSE_ID) — Research Purposes only",
            style = MaterialTheme.typography.titleMedium,
        )
        Text(APPLE_MODEL_RESEARCH_PURPOSES_NOTICE)
        Text(APPLE_MODEL_MODIFICATION_NOTICE)
        TextButton(shapes = ButtonDefaults.shapes(), onClick = { document = LicenseDocument.APPLE_MODEL }) {
            Text("View full Apple license")
        }

        Text("ONNX Runtime", style = MaterialTheme.typography.titleLarge)
        Text(
            "sift uses ONNX Runtime 1.31.0 to run imported ONNX models on this device. " +
                "Copyright (c) Microsoft Corporation. ONNX Runtime is licensed under the MIT License.",
        )
        TextButton(shapes = ButtonDefaults.shapes(), onClick = { document = LicenseDocument.ONNX_RUNTIME_MIT }) {
            Text("View MIT license")
        }
        TextButton(shapes = ButtonDefaults.shapes(), onClick = { document = LicenseDocument.ONNX_RUNTIME_THIRD_PARTY }) {
            Text("View third-party notices")
        }
    }

    document?.let { LicenseDocumentDialog(document = it, onDismiss = { document = null }) }
}

@Composable
private fun ModelNoticeCard(
    model: MobileClip2Model,
    label: String,
    onOpenSource: () -> Unit,
) {
    Card(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Text(label, style = MaterialTheme.typography.labelLarge)
            Text(model.displayName, style = MaterialTheme.typography.titleMedium)
            Text("Source: ${model.sourceName}")
            Text("ONNX Model Derivative of ${model.originalName}")
            Text(APPLE_MODEL_ATTRIBUTION)
            TextButton(shapes = ButtonDefaults.shapes(), onClick = onOpenSource) {
                Text("Open model source")
            }
        }
    }
}
