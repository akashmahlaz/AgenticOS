package com.agenticos.android.ui.kit

import android.app.Activity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import kotlin.math.min

/** The canvas artboard every screen is drawn on: 412 x 915. One canvas px is one design dp. */
const val DESIGN_W = 412f
const val DESIGN_H = 915f

/**
 * Lays a screen out on the exact 412 x 915 canvas artboard.
 *
 * The artboard is scaled as a whole (text included, font scale pinned to 1) so every
 * screen matches the canvas pixel for pixel on any phone. When the phone is wider or
 * taller than the artboard's shape, the frame grows in that direction: [FrameScope.ex]
 * is the extra width on each side and [FrameScope.ey] the extra height at the bottom.
 * Full-width bands stretch into the extra width and bottom-anchored parts (the dots,
 * the main button, the message bar) stay pinned to the bottom, as on the canvas.
 */
@Composable
fun DesignFrame(
    background: Brush,
    darkSystemBars: Boolean,
    modifier: Modifier = Modifier,
    content: @Composable FrameScope.() -> Unit,
) {
    SystemBarIcons(lightIcons = darkSystemBars)
    BoxWithConstraints(modifier.fillMaxSize().background(background)) {
        val scale = min(maxWidth.value / DESIGN_W, maxHeight.value / DESIGN_H)
        val frameW = maxWidth.value / scale
        val frameH = maxHeight.value / scale
        val outer = LocalDensity.current
        CompositionLocalProvider(LocalDensity provides Density(outer.density * scale, 1f)) {
            Box(
                Modifier
                    .align(Alignment.TopStart)
                    .requiredSize(frameW.dp, frameH.dp)
                    .clipToBounds(),
            ) {
                val scope = FrameScope(
                    box = this,
                    ex = ((frameW - DESIGN_W) / 2f).dp,
                    ey = (frameH - DESIGN_H).dp,
                )
                scope.content()
            }
        }
    }
}

@Stable
class FrameScope(private val box: BoxScope, val ex: Dp, val ey: Dp) : BoxScope by box {
    /** An element at canvas `left/top` with canvas `width/height`. */
    fun Modifier.at(left: Number, top: Number, width: Number, height: Number): Modifier =
        this.offset(ex + left.dp, top.dp).size(width.dp, height.dp)

    /** An element at canvas `left/top` that sizes itself. */
    fun Modifier.at(left: Number, top: Number): Modifier = this.offset(ex + left.dp, top.dp)

    /** An element at canvas `left/top` with a fixed `width` and its own height. */
    fun Modifier.atW(left: Number, top: Number, width: Number): Modifier =
        this.offset(ex + left.dp, top.dp).width(width.dp)

    /** An element pinned to the bottom: canvas `left/bottom` with `width/height`. */
    fun Modifier.atBottom(left: Number, bottom: Number, width: Number, height: Number): Modifier =
        this.offset(ex + left.dp, (DESIGN_H - bottom.toFloat() - height.toFloat()).dp + ey)
            .size(width.dp, height.dp)

    /** A band with `left: 0; right: 0` that also fills the extra width. */
    fun Modifier.band(top: Number, height: Number): Modifier =
        this.offset(0.dp, top.dp).size(DESIGN_W.dp + ex * 2, height.dp)

    /** `inset: 0` over the whole frame, extra space included. */
    fun Modifier.fill(): Modifier = this.offset(0.dp, 0.dp).size(DESIGN_W.dp + ex * 2, DESIGN_H.dp + ey)
}

private val Number.dp: Dp get() = this.toFloat().dp

/** Dark icons on light screens, light icons on the night screens. */
@Composable
private fun SystemBarIcons(lightIcons: Boolean) {
    val view = LocalView.current
    if (view.isInEditMode) return
    SideEffect {
        val window = (view.context as? Activity)?.window ?: return@SideEffect
        WindowCompat.getInsetsController(window, view).apply {
            isAppearanceLightStatusBars = !lightIcons
            isAppearanceLightNavigationBars = !lightIcons
        }
    }
}

fun solid(color: Color): Brush = Brush.verticalGradient(listOf(color, color))
