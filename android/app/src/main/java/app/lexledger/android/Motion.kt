package app.lexledger.android

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp

/**
 * Shared motion language for the Android client.
 *
 * Everything here is deliberately small and quick: interactions answer within about 100-220 ms,
 * larger surfaces settle over 220-360 ms. Compose honours the system animator duration scale, so
 * turning animations off in Android accessibility settings snaps every transition to its end state.
 */
object LedgerMotion {
    /** Emphasised decelerate, for elements that enter the screen. */
    val EnterEase = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)

    /** Standard easing for colour and opacity changes. */
    val StandardEase = FastOutSlowInEasing

    /** Quick feedback for press / toggle gestures. */
    val PressSpring = spring<Float>(dampingRatio = 0.55f, stiffness = 900f)

    /** Slightly softer spring for elements that grow or bounce back into place. */
    val ToggleSpring = spring<Float>(dampingRatio = 0.48f, stiffness = 520f)

    /** Gentler spring for layout changes such as a card revealing its answer. */
    val LayoutSpring = spring<IntSize>(dampingRatio = 0.86f, stiffness = 420f)
}

/** Subtle press-in feedback for custom clickable surfaces. */
@Composable
fun Modifier.bouncyClickable(
    enabled: Boolean = true,
    role: Role? = null,
    pressedScale: Float = 0.96f,
    onClick: () -> Unit,
): Modifier {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed && enabled) pressedScale else 1f,
        animationSpec = LedgerMotion.PressSpring,
        label = "pressScale",
    )
    return this
        .graphicsLayer {
            scaleX = scale
            scaleY = scale
        }
        .clickable(
            interactionSource = interaction,
            indication = LocalIndication.current,
            enabled = enabled,
            role = role,
            onClick = onClick,
        )
}

/** Press feedback for Material buttons that accept their own interaction source. */
@Composable
fun rememberPressScale(
    interactionSource: MutableInteractionSource,
    enabled: Boolean = true,
    pressedScale: Float = 0.96f,
): Float {
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed && enabled) pressedScale else 1f,
        animationSpec = LedgerMotion.PressSpring,
        label = "materialPressScale",
    )
    return scale
}

/** Fades and lifts a whole screen into view the first time it is composed. */
@Composable
fun Modifier.screenEnter(distanceDp: Int = 16, durationMillis: Int = 300): Modifier {
    val progress = remember { Animatable(0f) }
    LaunchedEffect(Unit) {
        progress.animateTo(1f, animationSpec = tween(durationMillis, easing = LedgerMotion.EnterEase))
    }
    return this.graphicsLayer {
        alpha = progress.value
        translationY = (1f - progress.value) * distanceDp.dp.toPx()
    }
}

/** Softly reveals content in place, cross-fading it with the placeholder it replaces. */
@Composable
fun RevealSwap(
    revealed: Boolean,
    modifier: Modifier = Modifier,
    label: String = "revealSwap",
    placeholder: @Composable () -> Unit,
    content: @Composable () -> Unit,
) {
    AnimatedContent(
        targetState = revealed,
        modifier = modifier,
        transitionSpec = {
            (
                fadeIn(tween(260, easing = LedgerMotion.EnterEase)) +
                    slideInVertically(tween(300, easing = LedgerMotion.EnterEase)) { it / 7 } +
                    scaleIn(tween(260, easing = LedgerMotion.EnterEase), initialScale = 0.97f)
                ) togetherWith (
                fadeOut(tween(120)) +
                    scaleOut(tween(140), targetScale = 0.985f)
                ) using SizeTransform(clip = false)
        },
        contentKey = { it },
        label = label,
    ) { show ->
        if (show) content() else placeholder()
    }
}

/** A dialog surface that scales and fades in when it is first shown. */
@Composable
fun AnimatedDialogSurface(
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(22.dp),
    color: Color = Color.White,
    tonalElevation: Dp = 0.dp,
    shadowElevation: Dp = 8.dp,
    content: @Composable () -> Unit,
) {
    var visible by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { visible = true }
    AnimatedVisibility(
        visible = visible,
        enter = fadeIn(tween(180)) + scaleIn(
            initialScale = 0.93f,
            animationSpec = tween(240, easing = LedgerMotion.EnterEase),
        ),
        exit = fadeOut(tween(120)) + scaleOut(tween(140), targetScale = 0.97f),
    ) {
        Surface(
            modifier = modifier,
            shape = shape,
            color = color,
            tonalElevation = tonalElevation,
            shadowElevation = shadowElevation,
            content = content,
        )
    }
}

/** Animates a section of a settings card opening and closing. */
@Composable
fun CollapsibleSection(
    expanded: Boolean,
    content: @Composable ColumnScope.() -> Unit,
) {
    AnimatedVisibility(
        visible = expanded,
        enter = expandVertically(
            animationSpec = tween(240, easing = LedgerMotion.EnterEase),
            expandFrom = androidx.compose.ui.Alignment.Top,
        ) + fadeIn(tween(200)),
        exit = shrinkVertically(
            animationSpec = tween(190, easing = LedgerMotion.StandardEase),
            shrinkTowards = androidx.compose.ui.Alignment.Top,
        ) + fadeOut(tween(120)),
    ) {
        androidx.compose.foundation.layout.Column(content = content)
    }
}

/** Exposes clip-free size changes for containers that grow as content is revealed. */
fun Modifier.softClip(): Modifier = this.clipToBounds()
