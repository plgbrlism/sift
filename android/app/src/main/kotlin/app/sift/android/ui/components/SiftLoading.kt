@file:OptIn(ExperimentalMaterial3ExpressiveApi::class)

package app.sift.android.ui.components

import android.graphics.Paint
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.graphics.shapes.Morph

@Composable
fun MorphCookie(
    morph: Morph,
    morphProgress: Float,
    rotation: Float,
    size: Dp,
    modifier: Modifier = Modifier,
    ringSweep: Float = 1f,
) {
    val color = MaterialTheme.colorScheme.primary
    Canvas(modifier = modifier.size(size)) {
        val stroke = (this.size.minDimension * 0.055f).coerceAtLeast(2.5f)
        val cubics = morph.asCubics(morphProgress)
        if (cubics.isEmpty()) return@Canvas
        val scale = this.size.minDimension * 0.24f
        val cx = this.size.width / 2f
        val cy = this.size.height / 2f
        val first = cubics.first()
        val anchorAngle = Math.toDegrees(
            kotlin.math.atan2(first.anchor0Y.toDouble(), first.anchor0X.toDouble())
        ).toFloat() + rotation
        val trailRadius = kotlin.math.hypot(
            first.anchor0X.toDouble(),
            first.anchor0Y.toDouble(),
        ).toFloat() * scale
        val trailSweep = 90f * ringSweep.coerceIn(0f, 1f)
        if (trailSweep > 0f && trailRadius > 0f) {
            drawArc(
                color = color,
                startAngle = anchorAngle - trailSweep,
                sweepAngle = trailSweep,
                useCenter = false,
                topLeft = Offset(cx - trailRadius, cy - trailRadius),
                size = androidx.compose.ui.geometry.Size(trailRadius * 2f, trailRadius * 2f),
                style = Stroke(stroke, cap = StrokeCap.Round),
            )
        }
        val path = android.graphics.Path()
        path.moveTo(cx + first.anchor0X * scale, cy + first.anchor0Y * scale)
        cubics.forEach { cubic ->
            path.cubicTo(
                cx + cubic.control0X * scale,
                cy + cubic.control0Y * scale,
                cx + cubic.control1X * scale,
                cy + cubic.control1Y * scale,
                cx + cubic.anchor1X * scale,
                cy + cubic.anchor1Y * scale,
            )
        }
        path.close()
        withTransform({ rotate(rotation, pivot = Offset(cx, cy)) }) {
            drawContext.canvas.nativeCanvas.drawPath(
                path,
                Paint().apply {
                    isAntiAlias = true
                    this.color = color.toArgb()
                },
            )
        }
    }
}

@Composable
fun SmallMorphCookie(
    active: Boolean,
    progress: Float,
    modifier: Modifier = Modifier,
) {
    val morph = remember { Morph(MaterialShapes.Cookie9Sided, MaterialShapes.Circle) }
    if (active) {
        val transition = rememberInfiniteTransition(label = "smallCookie")
        val morphProgress by transition.animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(
                animation = tween(1300, easing = FastOutSlowInEasing),
                repeatMode = RepeatMode.Reverse,
            ),
            label = "smallMorph",
        )
        val rotation by transition.animateFloat(
            initialValue = 0f,
            targetValue = 360f,
            animationSpec = infiniteRepeatable(
                animation = tween(2600, easing = LinearEasing),
                repeatMode = RepeatMode.Restart,
            ),
            label = "smallSpin",
        )
        MorphCookie(
            morph = morph,
            morphProgress = morphProgress,
            rotation = rotation,
            size = 40.dp,
            modifier = modifier,
            ringSweep = 1f,
        )
    } else {
        MorphCookie(
            morph = morph,
            morphProgress = progress.coerceIn(0f, 1f),
            rotation = progress * 180f,
            size = 40.dp,
            modifier = modifier,
            ringSweep = progress.coerceIn(0f, 1f),
        )
    }
}

@Composable
fun SiftLoading(
    message: String,
    modifier: Modifier = Modifier,
    compact: Boolean = false,
) {
    val transition = rememberInfiniteTransition(label = "siftLoading")
    val morphProgress by transition.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(1300, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "shapeMorph",
    )
    val rotation by transition.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(
            animation = tween(2600, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "shapeSpin",
    )
    val morph = remember { Morph(MaterialShapes.Cookie9Sided, MaterialShapes.Circle) }
    Column(
        modifier = modifier.semantics { contentDescription = message },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(if (compact) 8.dp else 18.dp),
    ) {
        MorphCookie(
            morph = morph,
            morphProgress = morphProgress,
            rotation = rotation,
            size = if (compact) 44.dp else 84.dp,
        )
        if (message.isNotBlank()) {
            Text(
                message,
                style = if (compact) MaterialTheme.typography.titleSmall else MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.Center,
            )
        }
        if (!compact) {
            LinearWavyProgressIndicator(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp),
            )
        }
    }
}
