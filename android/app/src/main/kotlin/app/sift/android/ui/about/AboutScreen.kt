package app.sift.android.ui.about

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
fun AboutScreen(
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text("About sift", style = MaterialTheme.typography.headlineSmall)
        Text(
            "Sort photos and videos into year, month, or week folders. " +
                "Everything runs offline on this device.",
            style = MaterialTheme.typography.bodyLarge,
        )
        Text(
            "Exact duplicate cleanup, trash, and undo are included. " +
                "Files move only after you review the plan and confirm.",
            style = MaterialTheme.typography.bodyMedium,
        )
        Text(
            "sift has no network permission and does not upload media.",
            style = MaterialTheme.typography.bodyMedium,
        )
    }
}
