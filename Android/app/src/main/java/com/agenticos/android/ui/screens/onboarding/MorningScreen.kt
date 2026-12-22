package com.agenticos.android.ui.screens.onboarding

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextAlign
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
import com.agenticos.android.ui.kit.typed

/*
 * Onboarding 1 of 3, "Say it once." (canvas: Story1).
 * Morning. You type one sentence; the agent pops out and the trip lands as a train
 * ticket, a beach and a calendar day. One loop is 9 seconds.
 */

private const val LOOP = 9000

private val BEACH by lazy {
    parseSvg(
        """<svg viewBox="0 0 136 104"><circle cx="100" cy="30" r="14" fill="#FFB067"/>""" +
            """<rect x="0" y="54" width="136" height="22" fill="#4C9BD6"/>""" +
            """<path d="M0 60 Q17 56 34 60 T68 60 T102 60 T136 60" fill="none" stroke="#FFFFFF" stroke-width="2" opacity="0.7"/>""" +
            """<rect x="0" y="76" width="136" height="28" fill="#F4D29A"/>""" +
            """<path d="M36 92 Q38 60 30 40" fill="none" stroke="#7A5232" stroke-width="3.5" stroke-linecap="round"/>""" +
            """<path d="M30 40 Q16 34 8 42 M30 40 Q22 26 12 26 M30 40 Q40 28 52 30 M30 40 Q44 38 50 48" fill="none" stroke="#2F8F5B" stroke-width="5" stroke-linecap="round"/></svg>""",
    )
}

private val CHAI by lazy {
    parseSvg(
        """<svg viewBox="0 0 56 96">""" +
            """<path class="steam" d="M20 30 Q14 22 20 14 Q26 6 20 -2" fill="none" stroke="#C9A27E" stroke-width="2" stroke-linecap="round"/>""" +
            """<path class="steam" style="animation-delay: 1.2s" d="M32 30 Q38 22 32 14 Q26 6 32 -2" fill="none" stroke="#C9A27E" stroke-width="2" stroke-linecap="round"/>""" +
            """<path d="M8 38 L48 38 L43 90 L13 90 Z" fill="#F7EDE2" stroke="#D9C4AE" stroke-width="1.5"/>""" +
            """<path d="M10 50 L46 50 L43 88 L13 88 Z" fill="#C8874A"/>""" +
            """<path d="M12 62 L44 62" stroke="#E5B27E" stroke-width="1.5" opacity="0.7"/></svg>""",
    )
}

// Keyframes, copied from the canvas CSS.
private val GLOW = Track(Ease.easeInOut, 0 to 1, 50 to 1.05, 100 to 1)
private val STEAM_Y = Track(Ease.easeOut, 0 to 6, 100 to -16)
private val STEAM_A = Track(Ease.easeOut, 0 to 0, 40 to 0.6, 100 to 0)
private val TYPE_SHOWN = Track(Ease.linear, 0 to 0, 4 to 0, 22 to 1, 100 to 1)
private val TYPE_A = Track(Ease.linear, 0 to 1, 86 to 1, 89 to 0, 100 to 0)
private val DONE_A = Track(Ease.easeOut, 0 to 0, 87 to 0, 91 to 1, 97 to 1, 100 to 0)
private val DONE_Y = Track(Ease.easeOut, 0 to 8, 87 to 8, 91 to 0, 100 to 0)
private val CARET = Track(Ease.steps(1), 0 to 1, 50 to 0, 100 to 1)
private val BOB = Track(Ease.easeInOut, 0 to 0, 50 to -4, 100 to 0)

/** The pop and fly keyframes share one shape: hidden, overshoot, rest, hide again. */
private class Fly(start: Int, peak: Int, rest: Int, fromX: Float, fromY: Float, angle: Float, overshoot: Float) {
    val x = Track(Ease.pop, 0 to fromX, start to fromX, peak to 0, 76 to 0, 84 to fromX, 100 to fromX)
    val y = Track(Ease.pop, 0 to fromY, start to fromY, peak to 0, 76 to 0, 84 to fromY, 100 to fromY)
    val s = Track(Ease.pop, 0 to 0.2, start to 0.2, peak to overshoot, rest to 1, 76 to 1, 84 to 0.2, 100 to 0.2)
    val r = Track(Ease.pop, 0 to 0, start to 0, peak to angle, 76 to angle, 84 to 0, 100 to 0)
    val a = Track(Ease.pop, 0 to 0, start to 0, peak to 1, 76 to 1, 84 to 0, 100 to 0)
}

private val FLY1 = Fly(30, 38, 41, 109f, 218f, -6f, 1.05f)
private val FLY2 = Fly(34, 42, 45, 0f, 298f, 3f, 1.05f)
private val FLY3 = Fly(38, 46, 49, -111f, 206f, 7f, 1.05f)

private val POP_Y = Track(Ease.pop, 0 to 84, 24 to 84, 30 to -8, 34 to 0, 78 to 0, 86 to 84, 100 to 84)
private val POP_S = Track(Ease.pop, 0 to 0.2, 24 to 0.2, 30 to 1.08, 34 to 1, 78 to 1, 86 to 0.2, 100 to 0.2)
private val POP_A = Track(Ease.pop, 0 to 0, 24 to 0, 30 to 1, 78 to 1, 86 to 0, 100 to 0)

@Composable
fun MorningScreen(onNext: () -> Unit, onSkip: () -> Unit) {
    val clock = rememberStoryClock()
    DesignFrame(background = solid(Color(0xFFFBF6EF)), darkSystemBars = false) {
        // Sunrise glow (600 x 600 circle, radial gradient to the farthest corner).
        Canvas(
            Modifier
                .at(-94, -260, 600, 600)
                .graphicsLayer { val s = clock.loop(6000, GLOW, 1f); scaleX = s; scaleY = s },
        ) {
            val r = size.width / 2f * 1.4142135f
            drawCircle(
                Brush.radialGradient(
                    0f to rgba(255, 170, 100, 0.85f),
                    0.35f to rgba(255, 205, 150, 0.55f),
                    0.7f to rgba(255, 230, 200, 0f),
                    center = center,
                    radius = r,
                ),
                radius = size.width / 2f,
            )
        }
        Box(Modifier.at(146, 46, 120, 120).graphicsLayer { alpha = 0.9f }.clip(round(60)).background(Color(0xFFFFB067)))

        TopLink("Skip", Ink.sec, onSkip)

        Ticket(clock)
        Beach(clock)
        CalendarCard(clock)

        // The agent pops out of the text box.
        Box(
            Modifier
                .at(170, 384, 72, 72)
                .graphicsLayer {
                    val p = clock.phase(LOOP)
                    if (p != null) {
                        translationY = POP_Y[p].dp.toPx()
                        scaleX = POP_S[p]; scaleY = POP_S[p]; alpha = POP_A[p]
                    }
                },
        ) {
            Agent(
                clock,
                Modifier
                    .fillMaxSize()
                    .graphicsLayer { translationY = clock.loop(2400, BOB, 0f).dp.toPx() }
                    .semantics { contentDescription = "Your agent" },
            )
        }

        SayBox(clock)

        Svg(
            CHAI,
            Modifier.at(30, 548, 56, 96),
            animator = { node ->
                val p = clock.phase(3000, node.delayMs)
                if (p == null) null else SvgMotion(dy = STEAM_Y[p], alpha = STEAM_A[p])
            },
        )

        T("Say it once.", css(58, 60, serif = true, tracking = -1), Modifier.atW(24, 664, DESIGN_W - 48))
        T(
            "Type it or say it, the way you\u2019d tell a friend over morning chai.",
            css(16, 24, color = Ink.sec),
            Modifier.atW(24, 734, 290),
        )
        StepDots(0, Ink.ink, Ink.dot, Modifier.atBottom(24, 52, 50, 8))
        NextButton(onNext)
    }
}

private fun Modifier.fly(clock: StoryClock, f: Fly, restAngle: Float): Modifier = this.graphicsLayer {
    val p = clock.phase(LOOP)
    if (p == null) {
        rotationZ = restAngle
    } else {
        translationX = f.x[p].dp.toPx(); translationY = f.y[p].dp.toPx()
        scaleX = f.s[p]; scaleY = f.s[p]; rotationZ = f.r[p]; alpha = f.a[p]
    }
}

private val CARD_SHADOW = rgba(120, 70, 20, 0.14f)

@Composable
private fun FrameScope.Ticket(clock: StoryClock) {
    Column(
        Modifier
            .at(28, 236, 138, 92)
            .fly(clock, FLY1, -6f)
            .boxShadow(round(14), 10, 30, CARD_SHADOW)
            .clip(round(14))
            .background(Color.White)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.SpaceBetween,
    ) {
        T("TRAIN", css(10, 12, 700, Ink.red, tracking = 1.2))
        T(
            buildAnnotatedString {
                append("Mumbai ")
                withStyle(span(15, 400, Ink.muted)) { append("to") }
                append(" Goa")
            },
            css(15, 18, 700),
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            T("Fri", css(11, 14, color = Ink.sec))
            T("6:10 AM", css(11, 14, color = Ink.sec))
        }
    }
}

@Composable
private fun FrameScope.Beach(clock: StoryClock) {
    Box(
        Modifier
            .at(138, 150, 136, 104)
            .fly(clock, FLY2, 3f)
            .boxShadow(round(16), 10, 30, CARD_SHADOW)
            .clip(round(16))
            .background(Color(0xFFFFE3B8)),
    ) {
        Svg(BEACH, Modifier.fillMaxSize())
    }
}

@Composable
private fun FrameScope.CalendarCard(clock: StoryClock) {
    Column(
        Modifier
            .at(250, 246, 134, 96)
            .fly(clock, FLY3, 7f)
            .boxShadow(round(14), 10, 30, CARD_SHADOW)
            .clip(round(14))
            .background(Color.White),
    ) {
        Box(Modifier.fillMaxWidth().height(24.dp).background(Ink.red), contentAlignment = Alignment.Center) {
            T("FRIDAY", css(10, 24, 700, Color.White, tracking = 1.4, align = TextAlign.Center))
        }
        Row(
            Modifier.fillMaxWidth().weight(1f),
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            T("26", css(40, 40, serif = true))
            Box(Modifier.clip(round(10)).background(Color(0xFFE8EEFF)).padding(horizontal = 8.dp, vertical = 3.dp)) {
                T("Goa", css(11, 11 * NORMAL, 600, Ink.blue))
            }
        }
    }
}

/** CSS `line-height: normal` for Roboto Flex (hhea ascent + descent over units per em). */
internal const val NORMAL = 1.171875f

@Composable
private fun FrameScope.SayBox(clock: StoryClock) {
    val caretShift = with(LocalDensity.current) { 3.dp.roundToPx() }
    Row(
        Modifier
            .at(24, 470, DESIGN_W - 48, 60)
            .boxShadow(round(30), 12, 36, rgba(120, 70, 20, 0.16f))
            .clip(round(30))
            .background(Color.White)
            .padding(start = 22.dp, end = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(Modifier.weight(1f).height(22.dp)) {
            // What you type, typed in.
            Row(
                Modifier
                    .graphicsLayer { alpha = clock.loop(LOOP, TYPE_A, 1f) }
                    .typed { clock.loop(LOOP, TYPE_SHOWN, 1f) },
            ) {
                T("Book my Goa trip for Friday", css(16, 22), Modifier.alignByBaseline(), nowrap = true)
                Box(
                    Modifier
                        .padding(start = 2.dp)
                        .size(1.5.dp, 17.dp)
                        .alignBy { it.measuredHeight - caretShift }
                        .graphicsLayer { alpha = clock.loop(1000, CARET, 1f) }
                        .background(Ink.blue),
                )
            }
            // And the agent's answer.
            Row(
                Modifier.graphicsLayer {
                    val p = clock.phase(LOOP)
                    alpha = if (p == null) 0f else DONE_A[p]
                    translationY = if (p == null) 0f else DONE_Y[p].dp.toPx()
                },
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Svg(Icons.check22, Modifier.size(18.dp), color = Ink.blue)
                T("Booked for Friday", css(16, 22, 600, Ink.blue), nowrap = true)
            }
        }
        Box(Modifier.size(40.dp), contentAlignment = Alignment.Center) {
            Svg(Icons.mic, Modifier.size(20.dp), color = Ink.sec)
        }
        Box(Modifier.size(48.dp).clip(round(24)).background(Ink.blue), contentAlignment = Alignment.Center) {
            Svg(Icons.arrowUp, Modifier.size(20.dp), color = Color.White)
        }
    }
}
