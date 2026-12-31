@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.model

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.LinearProgressIndicator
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
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import app.sift.android.model.APPLE_MODEL_ATTRIBUTION
import app.sift.android.model.APPLE_MODEL_CONSENT_COPY
import app.sift.android.model.APPLE_MODEL_CONSENT_WARNING
import app.sift.android.model.APPLE_MODEL_LICENSE_ID
import app.sift.android.model.APPLE_MODEL_LICENSE_NAME
import app.sift.android.model.APPLE_MODEL_MODIFICATION_NOTICE
import app.sift.android.model.APPLE_MODEL_RESEARCH_PURPOSES_NOTICE
import app.sift.android.model.ModelLicenseConsent
import app.sift.android.model.MobileClip2Model
import app.sift.android.model.hasCurrentModelConsent
import app.sift.android.ui.license.LicenseDocument
import app.sift.android.ui.license.LicenseDocumentDialog

@Composable
fun ModelSetupScreen(
    model: MobileClip2Model,
    consent: ModelLicenseConsent?,
    modelInstalled: Boolean,
    importInProgress: Boolean = false,
    onAcceptLicense: () -> Unit,
    onImportModel: () -> Unit,
    onEnableSemanticMode: () -> Unit,
    statusMessage: String? = null,
    modifier: Modifier = Modifier,
) {
    val hasConsent = hasCurrentModelConsent(model, consent)
    var checked by remember(model.modelId, hasConsent) { mutableStateOf(false) }
    var showLicense by remember { mutableStateOf(false) }
    val uriHandler = LocalUriHandler.current

    Column(
        modifier = modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text(
            text = "Set up Smart groups",
            style = MaterialTheme.typography.headlineSmall,
        )
        Text(
            text = "Smart groups use MobileCLIP2 on this device. " +
                "Model files are not included. You import them from local storage; sift does not download them.",
        )

        Card(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(model.displayName, style = MaterialTheme.typography.titleLarge)
                Text("ONNX Model Derivative")
                Text("Original model: ${model.originalName}")
                Text("Source: ${model.sourceName}")
                Text("Base export: ${model.baseName}")
                Text("License: $APPLE_MODEL_LICENSE_NAME ($APPLE_MODEL_LICENSE_ID)")
                Text(APPLE_MODEL_ATTRIBUTION)
                Text(APPLE_MODEL_RESEARCH_PURPOSES_NOTICE)
                Text(APPLE_MODEL_MODIFICATION_NOTICE)

                TextButton(shapes = ButtonDefaults.shapes(), onClick = { showLicense = true }) {
                    Text("View full license")
                }
                TextButton(shapes = ButtonDefaults.shapes(), onClick = { runCatching { uriHandler.openUri(model.sourceUrl) } }) {
                    Text("Open source page")
                }
            }
        }

        if (!hasConsent) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .toggleable(
                        value = checked,
                        role = Role.Checkbox,
                        onValueChange = { checked = it },
                    ),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Checkbox(checked = checked, onCheckedChange = null)
                Spacer(Modifier.width(8.dp))
                Text(APPLE_MODEL_CONSENT_COPY)
            }
            Text(APPLE_MODEL_CONSENT_WARNING)
            Button(
                shapes = ButtonDefaults.shapes(),
                onClick = onAcceptLicense,
                enabled = checked,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("Accept and continue")
            }
        } else if (importInProgress) {
            Text("Importing model")
            LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
        } else if (!modelInstalled) {
            Text("Model not installed. Import the model folder you saved on this device.")
            Button(
                shapes = ButtonDefaults.shapes(),
                onClick = onImportModel,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("Import model")
            }
        } else {
            Text("Model ready.")
            Button(
                shapes = ButtonDefaults.shapes(),
                onClick = onEnableSemanticMode,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("Enable Smart groups")
            }
        }

        statusMessage?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
        Spacer(Modifier.height(8.dp))
    }

    if (showLicense) {
        LicenseDocumentDialog(
            document = LicenseDocument.APPLE_MODEL,
            onDismiss = { showLicense = false },
        )
    }
}
