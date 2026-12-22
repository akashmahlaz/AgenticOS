package com.agenticos.android.ui.screens.onboarding

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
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
import com.agenticos.android.ui.kit.FrameScope
import com.agenticos.android.ui.kit.Icons
import com.agenticos.android.ui.kit.Ink
import com.agenticos.android.ui.kit.NextButton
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
import com.agenticos.android.ui.kit.solid
import com.agenticos.android.ui.kit.span

/*
 * Onboarding 2 of 3, "Live your day. I'll do the rest." (canvas: Story2).
 * Afternoon on the rooftop. A kite sways, the agent types on its laptop, and three
 * finished jobs pop up as chips. One loop is 9 seconds.
 */

private const val LOOP = 9000

private val KITE by lazy {
    parseSvg(
        """<svg viewBox="0 0 412 640"><g class="sway">""" +
            """<path d="M150 600 Q170 400 112 214" fill="none" stroke="#8C7A66" stroke-width="1.2"/>""" +
            """<path d="M110 150 L144 196 L110 246 L76 196 Z" fill="#E8573D"/>""" +
            """<path d="M110 150 L144 196 L110 196 Z" fill="#F2B233"/>""" +
            """<path d="M76 196 L144 196 M110 150 L110 246" stroke="#FFFFFF" stroke-width="1.2" opacity="0.8"/>""" +
            """<g class="tail"><path d="M110 246 Q100 262 112 278 Q124 294 110 310" fill="none" stroke="#2B44C4" stroke-width="1.6"/>""" +
            """<path d="M104 266 L116 262 L112 272 Z M106 296 L118 292 L114 302 Z" fill="#2B44C4"/></g>""" +
            """</g></svg>""",
    )
}

private val LAPTOP by lazy {
    parseSvg(
        """<svg viewBox="0 0 92 40"><path d="M14 4 H78 A4 4 0 0 1 82 8 V30 H10 V8 A4 4 0 0 1 14 4 Z" fill="#3A3D4A"/>""" +
            """<rect class="screen" x="16" y="9" width="60" height="16" rx="2" fill="#8FA7FF"/>""" +
            """<rect x="2" y="30" width="88" height="6" rx="3" fill="#575B6B"/></svg>""",
    )
}

private val SWAY = Track(Ease.easeInOut, 0 to -4, 50 to 5, 100 to -4)
private val TAIL = Track(Ease.easeInOut, 0 to -8, 50 to 8, 100 to -8)
private val DRIFT = Track(Ease.easeInOut, 0 to -20, 100 to 30)
private val TYPE2 = Track(Ease.easeInOut, 0 to 0, 50 to -3, 100 to 0)
private val SCREEN = Track(Ease.easeInOut, 0 to 0.55, 50 to 1, 100 to 0.55)

private class Chip(start: Int) {
    val a = Track(Ease.pop, 0 to 0, start to 0, start + 6 to 1, 88 to 1, 94 to 0, 100 to 0)
    val y = Track(Ease.pop, 0 to 12, start to 12, start + 6 to 0, 88 to 0, 94 to -4, 100 to -4)
    val s = Track(Ease.pop, 0 to 0.96, start to 0.96, start + 6 to 1, 100 to 1)
}

private val CHIPS = listOf(Chip(8), Chip(30), Chip(52))

@Composable
fun AfternoonScreen(onNext: () -> Unit, onSkip: () -> Unit) {
    val clock = rememberStoryClock()
    DesignFrame(
        background = Brush.verticalGradient(
            0f to Color(0xFFFFEFD6),
            0.55f to Color(0xFFFFF8EC),
            1f to Color(0xFFFFFBF5),
        ),
        darkSystemBars = false,
    ) {
        TopLink("Skip", Ink.sec, onSkip)

        // Sun and clouds.
        Box(
            Modifier
                .at(300, 96, 64, 64)
                .boxShadow(round(32), 0, 60, rgba(247, 195, 80, 0.35f), spread = 20)
                .clip(round(32))
                .background(Color(0xFFF7C350)),
        )
        Cloud(clock, 190, 170, 92, 28, 0.85f, delayMs = 0)
        Cloud(clock, 40, 96, 70, 22, 0.7f, delayMs = -6000)

        // The kite on its string, swaying from where the string is tied.
        Svg(
            KITE,
            Modifier.at(0, 0, DESIGN_W, 640),
            animator = { node ->
                when (node.cls) {
                    "sway" -> clock.phase(5000)?.let { SvgMotion(rotate = SWAY[it], origin = Offset(150f, 600f)) }
                    "tail" -> clock.phase(1600)?.let {
                        SvgMotion(rotate = TAIL[it], origin = Offset(node.box.center.x, node.box.top))
                    }
                    else -> null
                }
            },
        )

        // The rooftop with the water tank.
        Box(Modifier.at(32, 470, 66, 96).clip(round(30, 30, 6, 6)).background(Color(0xFF2C2C30)))
        Box(Modifier.at(32, 488, 66, 4).background(Color(0xFF45454B)))
        Box(Modifier.band(556, 84).background(Color(0xFFEAD8BF)))
        Box(Modifier.band(556, 12).background(Color(0xFFD9C2A2)))

        // The agent at work on its laptop.
        Box(Modifier.at(262, 470, 92, 90)) {
            Agent(
                clock,
                Modifier
                    .padding(start = 10.dp)
                    .size(64.dp)
                    .graphicsLayer { translationY = clock.loop(500, TYPE2, 0f).dp.toPx() }
                    .semantics { contentDescription = "Your agent" },
            )
            Svg(
                LAPTOP,
                Modifier.padding(top = 52.dp).size(92.dp, 40.dp),
                animator = { node ->
                    if (node.cls == "screen") clock.phase(1100)?.let { SvgMotion(alpha = SCREEN[it]) } else null
                },
            )
        }

        DoneChip(clock, 0, 252, "Hotel booked in Goa")
        DoneChip(clock, 1, 308, "Cab at 5:30 AM")
        DoneChip(clock, 2, 364, "Told Rohan you\u2019re in")

        T(
            buildAnnotatedString {
                append("Live your day.\n")
                withStyle(span(52, serif = true, italic = true, color = Ink.blue)) { append("I\u2019ll do the rest.") }
            },
            css(52, 54, serif = true, tracking = -1),
            Modifier.atW(24, 650, DESIGN_W - 48),
        )
        T("It keeps working after you put the phone down.", css(16, 24, color = Ink.sec), Modifier.atW(24, 768, 280))
        StepDots(1, Ink.ink, Ink.dot, Modifier.atBottom(24, 52, 50, 8))
        NextButton(onNext)
    }
}

@Composable
private fun FrameScope.Cloud(clock: StoryClock, x: Int, y: Int, w: Int, h: Int, opacity: Float, delayMs: Int) {
    Box(
        Modifier
            .at(x, y, w, h)
            .graphicsLayer {
                alpha = opacity
                translationX = (clock.phaseAlternate(14000, delayMs)?.let { DRIFT[it] } ?: 0f).dp.toPx()
            }
            .clip(round(h / 2f))
            .background(Color.White),
    )
}

@Composable
private fun FrameScope.DoneChip(clock: StoryClock, index: Int, top: Int, text: String) {
    val chip = CHIPS[index]
    Row(
        Modifier
            .at(172, top, DESIGN_W - 172 - 20, 46)
            .graphicsLayer {
                val p = clock.phase(LOOP)
                if (p != null) {
                    alpha = chip.a[p]; translationY = chip.y[p].dp.toPx(); scaleX = chip.s[p]; scaleY = chip.s[p]
                }
            }
            .boxShadow(round(23), 8, 24, rgba(120, 80, 20, 0.12f))
            .clip(round(23))
            .background(Color.White)
            .padding(start = 8.dp, end = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.size(30.dp).clip(round(15)).background(Color(0xFFE8EEFF)), contentAlignment = Alignment.Center) {
            Svg(Icons.check24, Modifier.size(16.dp), color = Ink.blue)
        }
        T(text, css(14, 18, 500))
    }
}
