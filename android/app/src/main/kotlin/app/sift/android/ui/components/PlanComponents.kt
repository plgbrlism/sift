package app.sift.android.ui.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.sift.android.ui.model.PlanAction
import app.sift.android.ui.model.PlanGroupUi
import app.sift.android.ui.model.PlanItemUi
import app.sift.android.ui.model.PlanSummaryUi
import java.text.NumberFormat

fun formatBytes(bytes: Long): String {
    val mb = bytes / 1_000_000.0
    return if (mb >= 1.0) String.format(java.util.Locale.US, "%.1f MB", mb) else "$bytes bytes"
}

fun exactBytes(bytes: Long): String = "${NumberFormat.getIntegerInstance(java.util.Locale.US).format(bytes)} bytes"

private val monthNames = listOf(
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
)

fun displayDestination(path: String): String {
    var value = path.removePrefix("Sift/")
    value = value.removePrefix("Dates/").removePrefix("SmartDays/")
    value = value.replace(Regex("""(\d{4})-(\d{2})""")) { match ->
        val year = match.groupValues[1]
        val month = match.groupValues[2].toIntOrNull() ?: 0
        if (month in 1..12) "$year / ${monthNames[month - 1]}" else match.value
    }
    value = value.replace(Regex("""\b\d{2}-([A-Za-z]+)\b""")) { match -> match.groupValues[1] }
    value = value.replace(Regex("""week-(\d+)"""), "Week $1")
    value = value.replace(Regex("""(\d{2})-(\d{2})-(\d{4})""")) { match ->
        val day = match.groupValues[1].toIntOrNull() ?: 0
        val month = match.groupValues[2].toIntOrNull() ?: 0
        if (day > 0 && month in 1..12) "${day} ${monthNames[month - 1]}" else match.value
    }
    return value.split('/')
        .map { it.trim() }
        .filter { it.isNotEmpty() }
        .joinToString(" / ")
        .replace(Regex("""\s+"""), " ")
}

@Composable
fun PlanCountText(summary: PlanSummaryUi, modifier: Modifier = Modifier) {
    Column(modifier = modifier) {
        Text(
            text = if (summary.workCount == 0) "Nothing to move" else "${summary.workCount} ${summary.itemNoun}",
            style = MaterialTheme.typography.displaySmall,
            fontWeight = FontWeight.SemiBold,
        )
        Text(
            text = summary.subtitle,
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
fun PlanStatsRow(summary: PlanSummaryUi, modifier: Modifier = Modifier) {
    val stats = buildList {
        if (summary.workCount > 0) add("${summary.workCount} to move")
        if (summary.inPlaceCount > 0) add("${summary.inPlaceCount} already there")
        if (summary.skippedCount > 0) add("${summary.skippedCount} skipped")
        if (summary.excludedCount > 0) add("${summary.excludedCount} excluded")
        if (summary.blockedCount > 0) add("${summary.blockedCount} blocked")
    }
    Row(
        modifier = modifier,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        stats.forEach { stat ->
            AssistChip(onClick = {}, enabled = false, label = { Text(stat) })
        }
    }
}

@Composable
fun WarningCard(text: String, modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier.fillMaxWidth(),
        color = MaterialTheme.colorScheme.tertiaryContainer,
        contentColor = MaterialTheme.colorScheme.onTertiaryContainer,
        shape = MaterialTheme.shapes.medium,
    ) {
        Row(
            modifier = Modifier.padding(16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Default.Warning, contentDescription = null)
            Spacer(Modifier.width(12.dp))
            Text(text, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

@Composable
fun PlanGroupRow(
    group: PlanGroupUi,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val container = if (selected) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.surfaceVariant
    val interaction = remember { MutableInteractionSource() }
    Card(
        modifier = modifier
            .fillMaxWidth()
            .pressScale(interaction, pressedScale = 0.98f)
            .clickable(
                interactionSource = interaction,
                indication = null,
                role = Role.Button,
                onClick = onClick,
            )
            .semantics { contentDescription = "${group.label}. ${group.countLabel}" },
        colors = CardDefaults.cardColors(containerColor = container),
    ) {
        Column(Modifier.padding(16.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = group.label,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.weight(1f),
                )
                if (group.hasAttention) {
                    Text(
                        text = "Needs attention",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }
            Spacer(Modifier.height(4.dp))
            Text(
                text = displayDestination(group.destination),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.MiddleEllipsis,
            )
            Text(
                text = group.countLabel,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}

@Composable
fun PlanItemRow(
    item: PlanItemUi,
    modifier: Modifier = Modifier,
    trailing: @Composable (() -> Unit)? = null,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(vertical = 10.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                text = item.name,
                style = MaterialTheme.typography.titleSmall,
                maxLines = 1,
                overflow = TextOverflow.MiddleEllipsis,
            )
            Text(
                text = "${displayDestination(item.currentFolder)} → ${displayDestination(item.newFolder)}",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = item.capture,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (item.action != PlanAction.Move) {
                Spacer(Modifier.height(4.dp))
                ActionBadge(item.action)
            }
        }
        if (trailing != null) {
            Spacer(Modifier.width(8.dp))
            trailing()
        }
    }
}

@Composable
fun ActionBadge(action: PlanAction) {
    val label = when (action) {
        PlanAction.Move -> "Move"
        PlanAction.Skip -> "Skipped"
        PlanAction.Exclude -> "Excluded"
        PlanAction.InPlace -> "Already there"
        PlanAction.Blocked -> "Blocked"
    }
    val color = when (action) {
        PlanAction.Blocked -> MaterialTheme.colorScheme.errorContainer
        else -> MaterialTheme.colorScheme.secondaryContainer
    }
    val onColor = when (action) {
        PlanAction.Blocked -> MaterialTheme.colorScheme.onErrorContainer
        else -> MaterialTheme.colorScheme.onSecondaryContainer
    }
    Surface(color = color, contentColor = onColor, shape = MaterialTheme.shapes.small) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelMedium,
            modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
        )
    }
}

@Composable
fun FixtureNotice(modifier: Modifier = Modifier) {
    Surface(
        modifier = modifier.fillMaxWidth(),
        color = MaterialTheme.colorScheme.tertiaryContainer,
        contentColor = MaterialTheme.colorScheme.onTertiaryContainer,
    ) {
        Text(
            text = "Preview data · no files change",
            style = MaterialTheme.typography.labelMedium,
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
        )
    }
}
