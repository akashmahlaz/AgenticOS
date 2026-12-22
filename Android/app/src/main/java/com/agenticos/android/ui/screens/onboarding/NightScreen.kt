package com.agenticos.android.ui.screens.onboarding

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.agenticos.android.ui.kit.Agent
import com.agenticos.android.ui.kit.DESIGN_W
import com.agenticos.android.ui.kit.DesignFrame
import com.agenticos.android.ui.kit.Ease
import com.agenticos.android.ui.kit.EllipseCornerShape
import com.agenticos.android.ui.kit.FrameScope
import com.agenticos.android.ui.kit.Ink
import com.agenticos.android.ui.kit.LabelArrow
import com.agenticos.android.ui.kit.StepDots
import com.agenticos.android.ui.kit.StoryClock
import com.agenticos.android.ui.kit.Svg
import com.agenticos.android.ui.kit.SvgMotion
import com.agenticos.android.ui.kit.T
import com.agenticos.android.ui.kit.TopLink
import com.agenticos.android.ui.kit.Track
import com.agenticos.android.ui.kit.boxShadow
import com.agenticos.android.ui.kit.css
import com.agenticos.android.ui.kit.loop
import com.agenticos.android.ui.kit.parseSvg
import com.agenticos.android.ui.kit.rememberStoryClock
import com.agenticos.android.ui.kit.rgba
import com.agenticos.android.ui.kit.round
import com.agenticos.android.ui.kit.span
import com.agenticos.android.ui.kit.squeeze

/*
 * Onboarding 3 of 3, "Wake up to it done." (canvas: Story3Lanterns, "Night, take 2").
 * Night over the city. Each finished job rises as a sky lantern with its name, the
 * agent falls asleep on the rooftop, and dawn comes up. One loop is 12 seconds.
 */

private const val LOOP = 12000

private fun windows(vararg xy: Int): String =
    xy.toList().chunked(2).joinToString("") { (x, y) ->
        """<rect class="winoff" x="$x" y="$y" width="6" height="8" rx="1" fill="#FFD27A"/>"""
    }

private fun block(x: Int, y: Int, w: Int, h: Int) = """<rect x="$x" y="$y" width="$w" height="$h" fill="#1A2350"/>"""

private val CITY by lazy {
    val stars = listOf(
        Triple(40, 120, "2" to 0), Triple(96, 70, "1.5" to 600), Triple(150, 250, "2" to 1200),
        Triple(240, 60, "1.5" to 300), Triple(60, 300, "1.5" to 1800), Triple(370, 280, "2" to 900),
        Triple(280, 320, "1.5" to 2100), Triple(170, 40, "1.5" to 1500), Triple(30, 380, "2" to 400),
        Triple(390, 120, "1.5" to 1100),
    ).joinToString("") { (x, y, rd) ->
        """<circle class="tw" style="animation-delay: ${rd.second}ms" cx="$x" cy="$y" r="${rd.first}" fill="#FFFFFF"/>"""
    }
    parseSvg(
        """<svg viewBox="0 0 412 560">$stars""" +
            """<path d="M330 66 A34 34 0 1 0 372 118 A27 27 0 1 1 330 66 Z" fill="#FFE9B8"/>""" +
            block(0, 470, 54, 90) + windows(8, 482, 22, 482, 8, 500, 8, 518, 36, 518, 22, 536, 36, 536) +
            block(50, 440, 60, 120) + windows(86, 452, 58, 470, 58, 506, 86, 506, 58, 524, 72, 524, 86, 524, 72, 542) +
            block(108, 480, 40, 80) + windows(130, 510, 116, 528, 130, 528) +
            block(146, 452, 58, 108) + windows(154, 464, 154, 482, 154, 500, 182, 518, 168, 536) +
            block(202, 486, 46, 74) + windows(224, 498, 224, 516) +
            block(246, 430, 62, 130) + windows(282, 442, 296, 478, 254, 514, 296, 514, 268, 532, 282, 532, 296, 532) +
            block(306, 466, 52, 94) + windows(328, 478, 342, 478, 342, 496, 342, 532) +
            block(356, 446, 56, 114) + windows(378, 476, 392, 476, 364, 494, 378, 494, 378, 512, 392, 512) +
            "</svg>",
    )
}

private val DAWN = Track(Ease.easeInOut, 0 to 0, 62 to 0, 86 to 0.9, 93 to 0.9, 100 to 0)
private val TWINKLE = Track(Ease.easeInOut, 0 to 0.25, 50 to 1, 100 to 0.25)
private val WINOFF = Track(Ease.ease, 0 to 1, 66 to 1, 80 to 0.15, 94 to 0.15, 100 to 1)
private val AWAKE = Track(Ease.ease, 0 to 1, 58 to 1, 62 to 0, 94 to 0, 100 to 1)
private val ASLEEP = Track(Ease.ease, 0 to 0, 58 to 0, 62 to 1, 94 to 1, 100 to 0)
private val FLICKER = Track(Ease.easeInOut, 0 to 1, 50 to 0.75, 100 to 1)

/** A lantern rises from the rooftop, slows, and settles; its name shows for a while. */
private class Lantern(
    val left: Int,
    val top: Int,
    val label: String,
    s: Int,
    fromX: Float,
    fromY: Float,
    midX: Float,
    midY: Float,
) {
    val x = Track(Ease.glide, 0 to fromX, s to fromX, s + 10 to midX, s + 20 to 0, 100 to 0)
    val y = Track(Ease.glide, 0 to fromY, s to fromY, s + 10 to midY, s + 20 to 0, 100 to 0)
    val scale = Track(Ease.glide, 0 to 0.5, s to 0.5, s + 10 to 0.8, s + 20 to 1, 100 to 1)
    val a = Track(Ease.glide, 0 to 0, s to 0, s + 2 to 1, 92 to 1, 98 to 0, 100 to 0)
    val labelA = Track(Ease.ease, 0 to 0, s to 0, s + 3 to 1, s + 28 to 1, s + 34 to 0, 100 to 0)
}

private val LANTERNS = listOf(
    Lantern(90, 170, "Hotel booked", 4, 175f, 308f, 93f, 139f),
    Lantern(200, 110, "Cab at 5:30 AM", 20, 65f, 368f, 43f, 166f),
    Lantern(320, 190, "Told Rohan", 36, -55f, 288f, -11f, 130f),
)

private val CREAM = Ink.cream
private val CREAM_35 = rgba(251, 246, 239, 0.35f)

@Composable
fun NightScreen(onGetStarted: () -> Unit, onLogIn: () -> Unit) {
    val clock = rememberStoryClock()
    DesignFrame(
        background = Brush.verticalGradient(
            0f to Color(0xFF141C40),
            0.6f to Color(0xFF22306A),
            1f to Color(0xFF2B3B7C),
        ),
        darkSystemBars = true,
    ) {
        // Dawn comes up at the end of the loop.
        Box(
            Modifier
                .fill()
                .graphicsLayer { alpha = clock.loop(LOOP, DAWN, 0f) }
                .background(
                    Brush.verticalGradient(
                        0f to Color(0xFFF5B78E),
                        0.45f to Color(0xFFF9D3B0),
                        0.7f to Color(0xFFFCE7D2),
                        1f to Color(0xFFFCE7D2),
                    ),
                ),
        )

        Svg(
            CITY,
            Modifier.at(0, 0, DESIGN_W, 560),
            animator = { node ->
                when (node.cls) {
                    "tw" -> clock.phase(3000, node.delayMs)?.let { SvgMotion(alpha = TWINKLE[it]) }
                    "winoff" -> clock.phase(LOOP)?.let { SvgMotion(alpha = WINOFF[it]) }
                    else -> null
                }
            },
        )

        TopLink("Log in", CREAM, onLogIn)
        StepDots(2, CREAM, CREAM_35, Modifier.at(24, 60, 50, 8))

        LANTERNS.forEach { SkyLantern(clock, it) }

        // Our rooftop, the same one as the afternoon.
        Box(Modifier.at(32, 470, 66, 96).clip(round(30, 30, 6, 6)).background(Color(0xFF0F1328)))
        Box(Modifier.band(556, 84).background(Color(0xFF2E3B76)))
        Box(Modifier.band(556, 12).background(Color(0xFF3A4886)))

        Box(Modifier.at(250, 492, 64, 64).semantics { contentDescription = "Your agent" }) {
            Agent(clock, Modifier.fillMaxSize().graphicsLayer { alpha = clock.loop(LOOP, AWAKE, 1f) })
            Agent(clock, Modifier.fillMaxSize().graphicsLayer { alpha = clock.loop(LOOP, ASLEEP, 0f) }, asleep = true)
        }

        T(
            buildAnnotatedString {
                append("Wake up\n")
                withStyle(span(54, serif = true, italic = true, color = Color(0xFFFFE9B8))) { append("to it done.") }
            },
            css(54, 56, color = CREAM, serif = true, tracking = -1),
            Modifier.atW(24, 664, DESIGN_W - 48),
        )
        T(
            "Every finished job floats up like a lantern while you sleep.",
            css(15, 22, color = rgba(251, 246, 239, 0.8f)),
            Modifier.atW(24, 784, DESIGN_W - 48),
        )
        Box(
            Modifier
                .atBottom(24, 24, DESIGN_W - 48, 60)
                .squeeze(onGetStarted, label = "Get started")
                .clip(round(30))
                .background(CREAM),
            contentAlignment = Alignment.Center,
        ) {
            LabelArrow("Get started", Ink.ink)
        }
    }
}

private val LANTERN_SHAPE = EllipseCornerShape(10f to 8f, 10f to 8f, 14f to 18f, 14f to 18f)

@Composable
private fun FrameScope.SkyLantern(clock: StoryClock, l: Lantern) {
    Box(
        Modifier
            .at(l.left, l.top, 34, 44)
            .graphicsLayer {
                val p = clock.phase(LOOP)
                if (p != null) {
                    translationX = l.x[p].dp.toPx(); translationY = l.y[p].dp.toPx()
                    scaleX = l.scale[p]; scaleY = l.scale[p]; alpha = l.a[p]
                }
            },
    ) {
        Box(
            Modifier
                .fillMaxSize()
                .graphicsLayer { alpha = clock.loop(1400, FLICKER, 1f) }
                .boxShadow(LANTERN_SHAPE, 0, 26, rgba(255, 160, 70, 0.45f), spread = 10)
                .clip(LANTERN_SHAPE)
                .background(Brush.verticalGradient(listOf(Color(0xFFFF8F3A), Color(0xFFFFC766)))),
        )
        Box(Modifier.offset(13.dp, 32.dp).size(8.dp).clip(round(4)).background(Color(0xFFFFF4C9)))
        Box(
            Modifier
                .fillMaxWidth()
                .offset(y = 52.dp)
                .wrapContentWidth(Alignment.CenterHorizontally, unbounded = true)
                .graphicsLayer { alpha = clock.loop(LOOP, l.labelA, 1f) },
        ) {
            T(
                l.label,
                css(12, 16, 600, Ink.ink),
                Modifier
                    .clip(round(12))
                    .background(rgba(251, 246, 239, 0.95f))
                    .padding(horizontal = 10.dp, vertical = 4.dp),
                nowrap = true,
            )
        }
    }
}
