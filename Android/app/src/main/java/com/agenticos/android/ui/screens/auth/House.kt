package com.agenticos.android.ui.screens.auth

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import com.agenticos.android.ui.kit.Ease
import com.agenticos.android.ui.kit.FrameScope
import com.agenticos.android.ui.kit.StoryClock
import com.agenticos.android.ui.kit.Svg
import com.agenticos.android.ui.kit.SvgMotion
import com.agenticos.android.ui.kit.T
import com.agenticos.android.ui.kit.Track
import com.agenticos.android.ui.kit.boxShadow
import com.agenticos.android.ui.kit.css
import com.agenticos.android.ui.kit.loop
import com.agenticos.android.ui.kit.parseSvg
import com.agenticos.android.ui.kit.rgba
import com.agenticos.android.ui.kit.round
import com.agenticos.android.ui.kit.typed

/*
 * The front door both sign-up and log-in stand in front of (canvas: SignUpStory,
 * LogInStory). The wall, the warm light behind the door, the toran, the nameplate,
 * the letterbox, the step and the diya are the same on both; what happens differs.
 */

private val TORAN by lazy {
    val flowers = listOf(18 to 6.0, 32 to 10.5, 46 to 14.0, 60 to 16.5, 74 to 18.0, 88 to 18.5, 102 to 18.0, 116 to 16.5, 130 to 14.0, 144 to 10.5, 158 to 6.0)
        .mapIndexed { i, (x, y) -> """<circle cx="$x" cy="$y" r="6" fill="${if (i % 2 == 0) "#F7C948" else "#F2A33A"}"/>""" }
        .joinToString("")
    val leaves = listOf(25 to 18, 53 to 25, 81 to 28, 109 to 27, 137 to 22, 165 to 13)
        .joinToString("") { (x, y) -> """<path d="M$x $y l-5 14 l5 6 l5 -6 z" fill="#3F8F4E"/>""" }
    parseSvg("""<svg viewBox="0 0 170 40">$flowers$leaves</svg>""")
}

private val LETTER by lazy {
    parseSvg("""<svg viewBox="0 0 46 30"><path d="M2 3 L23 17 L44 3" fill="none" stroke="#C9B8A4" stroke-width="1.5"/></svg>""")
}

val KEY by lazy {
    parseSvg(
        """<svg viewBox="0 0 40 16"><path d="M2 8 H26 M6 8 V13 M11 8 V12" stroke="#D9A441" stroke-width="3" stroke-linecap="round"/>""" +
            """<circle cx="32" cy="8" r="6" fill="none" stroke="#D9A441" stroke-width="3"/></svg>""",
    )
}

private val DIYA by lazy {
    parseSvg(
        """<svg viewBox="0 0 34 34"><path class="flame" d="M17 4 Q22 12 17 18 Q12 12 17 4 Z" fill="#FFB23E"/>""" +
            """<path d="M4 20 Q17 34 30 20 Z" fill="#B8642E"/></svg>""",
    )
}

private val FLAME_X = Track(Ease.easeInOut, 0 to 1, 50 to 0.9, 100 to 1)
private val FLAME_Y = Track(Ease.easeInOut, 0 to 1, 50 to 1.12, 100 to 1)

/** The glow at the top of both screens (radial gradient to the farthest corner). */
@Composable
fun FrameScope.TopGlow() {
    Canvas(Modifier.at(-94, -300, 600, 600)) {
        drawCircle(
            Brush.radialGradient(
                0f to rgba(255, 175, 110, 0.7f),
                0.4f to rgba(255, 215, 170, 0.4f),
                0.7f to rgba(255, 235, 210, 0f),
                center = center,
                radius = size.width / 2f * 1.4142135f,
            ),
            radius = size.width / 2f,
        )
    }
}

/** The wall and the warm light in the doorway. Drawn before the agent. */
@Composable
fun FrameScope.WallAndLight() {
    Box(Modifier.band(150, 290).background(Color(0xFFF3E2CB)))
    Box(Modifier.band(150, 10).background(Color(0xFFE7D1B3)))
    Canvas(Modifier.at(140, 206, 132, 214).clip(round(66, 66, 0, 0))) {
        // circle at 50% 70%, sized to the farthest corner
        val c = Offset(size.width * 0.5f, size.height * 0.7f)
        val r = kotlin.math.hypot(c.x, c.y)
        drawRect(Brush.radialGradient(0f to Color(0xFFFFE6B0), 0.7f to Color(0xFFFFC978), center = c, radius = r))
    }
}

/**
 * The blue door, hinged on its left. [angle] is the CSS `rotateY` in degrees (0 = shut,
 * -72 = open), read at draw time.
 */
@Composable
fun FrameScope.Door(angle: () -> Float) {
    Box(
        Modifier
            .at(140, 206, 132, 214)
            .graphicsLayer {
                transformOrigin = TransformOrigin(0f, 0.5f)
                rotationY = angle()
                cameraDistance = 700f * density // CSS perspective(700px)
            }
            .clip(round(66, 66, 0, 0))
            .background(Color(0xFF2B44C4))
            .border(6.dp, Color(0xFF2338A6), round(66, 66, 0, 0)),
    ) {
        val panelEdge = rgba(255, 255, 255, 0.18f)
        Box(Modifier.offset(22.dp, 40.dp).size(88.dp, 64.dp).border(2.dp, panelEdge, round(44, 44, 6, 6)))
        Box(Modifier.offset(22.dp, 118.dp).size(88.dp, 70.dp).border(2.dp, panelEdge, round(6)))
        Box(Modifier.offset(110.dp, 116.dp).size(8.dp, 18.dp).clip(round(4)).background(Color(0xFFD9A441)))
    }
}

/** Toran, nameplate, letterbox, keyhole, step and diya. [plateShown] types the name in. */
@Composable
fun FrameScope.Porch(name: String, plateShown: () -> Float) {
    Svg(TORAN, Modifier.at(121, 192, 170, 40))

    Box(
        Modifier
            .at(34, 262, 92, 42)
            .boxShadow(round(8), 4, 10, rgba(120, 80, 20, 0.2f))
            .clip(round(8))
            .background(Brush.verticalGradient(listOf(Color(0xFFE4B656), Color(0xFFC9963A)))),
        contentAlignment = Alignment.Center,
    ) {
        T(name, css(22, 24, color = Color(0xFF4A3110), serif = true), Modifier.typed(plateShown), nowrap = true)
    }

    Box(Modifier.at(300, 280, 56, 44).clip(round(8, 8, 4, 4)).background(Color(0xFFE8573D))) {
        Box(Modifier.padding(start = 10.dp, top = 10.dp).size(36.dp, 4.dp).clip(round(2)).background(Color(0xFF9E3324)))
    }
}

@Composable
fun FrameScope.KeyholeStepDiya(clock: StoryClock) {
    Box(Modifier.at(254, 333, 6, 10).clip(round(3)).background(Color(0xFF1B2A7A)))
    Box(Modifier.at(116, 420, 180, 16).clip(round(4)).background(Color(0xFFD9C2A2)))
    Svg(
        DIYA,
        Modifier.at(82, 400, 34, 34),
        animator = { node ->
            if (node.cls == "flame") {
                clock.phase(1200)?.let { SvgMotion(sx = FLAME_X[it], sy = FLAME_Y[it], origin = Offset(17f, 18f)) }
            } else {
                null
            }
        },
    )
}

/** A letter drops into the letterbox (sign-up). */
@Composable
fun FrameScope.Letter(clock: StoryClock, loopMs: Int) {
    val a = Track(Ease.glide, 0 to 0, 36 to 0, 42 to 1, 46 to 1, 50 to 0, 100 to 0)
    val y = Track(Ease.glide, 0 to -40, 36 to -40, 42 to 0, 46 to 22, 50 to 26, 100 to 26)
    val r = Track(Ease.glide, 0 to -8, 36 to -8, 42 to 0, 100 to 0)
    val sy = Track(Ease.glide, 0 to 1, 42 to 1, 46 to 0.6, 50 to 0.3, 100 to 0.3)
    Box(
        Modifier
            .at(304, 250, 46, 30)
            .graphicsLayer {
                val p = clock.phase(loopMs)
                if (p == null) {
                    alpha = 0f
                } else {
                    alpha = a[p]; translationY = y[p].dp.toPx(); rotationZ = r[p]; scaleY = sy[p]
                }
            }
            .boxShadow(round(4), 4, 10, rgba(0, 0, 0, 0.12f))
            .clip(round(4))
            .background(Color.White),
    ) {
        Svg(LETTER, Modifier.fillMaxSize())
    }
}

/**
 * The key slides in, turns in the lock, and goes. Percent stops from the canvas:
 * it appears at [start], stays turned until [hold], and is gone at [gone].
 */
@Composable
fun FrameScope.TurningKey(clock: StoryClock, loopMs: Int, start: Int, hold: Int, gone: Int) {
    val a = Track(Ease.easeInOut, 0 to 0, start to 0, start + 4 to 1, hold to 1, gone to 0, 100 to 0)
    val x = Track(Ease.easeInOut, 0 to 40, start to 40, start + 4 to 0, 100 to 0)
    val r = Track(Ease.easeInOut, 0 to 0, start + 6 to 0, start + 10 to 90, 100 to 90)
    Svg(
        KEY,
        Modifier
            .at(256, 330, 40, 16)
            .graphicsLayer {
                val p = clock.phase(loopMs)
                if (p == null) {
                    alpha = 0f
                } else {
                    // transform-origin: 2px 8px
                    transformOrigin = TransformOrigin(2f / 40f, 0.5f)
                    alpha = a[p]; translationX = x[p].dp.toPx(); rotationZ = r[p]
                }
            },
    )
}
