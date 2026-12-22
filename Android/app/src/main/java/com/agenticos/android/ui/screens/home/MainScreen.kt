package com.agenticos.android.ui.screens.home

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.agenticos.android.ui.kit.Agent
import com.agenticos.android.ui.kit.COOKIE
import com.agenticos.android.ui.kit.DESIGN_W
import com.agenticos.android.ui.kit.DesignFrame
import com.agenticos.android.ui.kit.Ease
import com.agenticos.android.ui.kit.FrameScope
import com.agenticos.android.ui.kit.Icons
import com.agenticos.android.ui.kit.Ink
import com.agenticos.android.ui.kit.StoryClock
import com.agenticos.android.ui.kit.Svg
import com.agenticos.android.ui.kit.SvgDoc
import com.agenticos.android.ui.kit.SvgMotion
import com.agenticos.android.ui.kit.T
import com.agenticos.android.ui.kit.Track
import com.agenticos.android.ui.kit.boxShadow
import com.agenticos.android.ui.kit.css
import com.agenticos.android.ui.kit.drawSvg
import com.agenticos.android.ui.kit.loop
import com.agenticos.android.ui.kit.morphPath
import com.agenticos.android.ui.kit.parseSvg
import com.agenticos.android.ui.kit.rememberStoryClock
import com.agenticos.android.ui.kit.rgba
import com.agenticos.android.ui.kit.round
import com.agenticos.android.ui.kit.solid
import com.agenticos.android.ui.kit.span
import com.agenticos.android.ui.kit.squeeze
import com.agenticos.android.ui.kit.tap
import com.agenticos.android.ui.kit.typed
import java.time.LocalTime

/*
 * The main window (canvas: MainStory, MainStoryNight). The same picture-book world:
 * the sky follows the time of day, the agent floats while it works, each step lands
 * in a list, and anything that spends money waits on a card for you to say yes.
 * The content is the canvas's sample conversation; real threads plug in here later.
 */

enum class TimeOfDay { Morning, Afternoon, Night }

fun timeOfDayNow(now: LocalTime = LocalTime.now()): TimeOfDay = when (now.hour) {
    in 5..11 -> TimeOfDay.Morning
    in 12..16 -> TimeOfDay.Afternoon
    else -> TimeOfDay.Night
}

/** The three palettes from the canvas's `timeOfDay` switch. */
class Palette(
    val bg: Color,
    val glow: Color,
    val ink: Color,
    val sub: Color,
    val slip: Color,
    val slipText: Color,
    val card: Color,
    val line: Color,
    val line2: Color,
    val accent: Color,
    val greeting: String,
    val dark: Boolean,
)

fun palette(t: TimeOfDay): Palette = when (t) {
    TimeOfDay.Morning -> Palette(
        Color(0xFFFBF6EF), rgba(255, 170, 100, 0.55f), Ink.ink, Color(0xFF6F6B73), Ink.ink, Ink.cream,
        Color.White, Color(0xFFE6DCCF), Color(0xFFD9CDBE), Ink.blue, "Good morning", dark = false,
    )
    TimeOfDay.Afternoon -> Palette(
        Color(0xFFFFF8EC), rgba(247, 195, 80, 0.45f), Ink.ink, Color(0xFF6F6B73), Ink.ink, Ink.cream,
        Color.White, Color(0xFFEADFCB), Color(0xFFD9CDBE), Ink.blue, "Good afternoon", dark = false,
    )
    TimeOfDay.Night -> Palette(
        Color(0xFF1A2350), rgba(130, 150, 255, 0.35f), Ink.cream, rgba(251, 246, 239, 0.68f), Ink.cream, Ink.ink,
        Color(0xFF26326E), rgba(251, 246, 239, 0.16f), rgba(251, 246, 239, 0.3f), Color(0xFFFFE9B8), "Good evening",
        dark = true,
    )
}

private val FLOAT = Track(Ease.easeInOut, 0 to 0, 50 to -3, 100 to 0)
private val LIVE = Track(Ease.linear, 0 to 0, 6 to 0, 60 to 1, 92 to 1, 100 to 0)

private val BEACH_THUMB by lazy {
    parseSvg(
        """<svg viewBox="0 0 74 56"><circle cx="54" cy="16" r="8" fill="#FFB067"/>""" +
            """<rect y="30" width="74" height="12" fill="#4C9BD6"/><rect y="42" width="74" height="14" fill="#F4D29A"/>""" +
            """<path d="M20 50 Q21 34 16 22" fill="none" stroke="#7A5232" stroke-width="2.5" stroke-linecap="round"/>""" +
            """<path d="M16 22 Q8 18 3 23 M16 22 Q12 14 6 14 M16 22 Q22 15 29 16" fill="none" stroke="#2F8F5B" stroke-width="3.5" stroke-linecap="round"/></svg>""",
    )
}

private val WORKING_MARK by lazy {
    parseSvg("""<svg viewBox="0 0 48 48"><g class="spin"><path class="morph" d="$COOKIE" fill="#2B44C4"/></g></svg>""")
}

@Composable
fun MainScreen(
    timeOfDay: TimeOfDay = timeOfDayNow(),
    onOpenThreads: () -> Unit = {},
    onAccount: () -> Unit = {},
    onBook: () -> Unit = {},
    onOtherTimes: () -> Unit = {},
    onAttach: () -> Unit = {},
    onSpeak: () -> Unit = {},
    onStop: () -> Unit = {},
    onSend: (String) -> Unit = {},
) {
    val t = palette(timeOfDay)
    val clock = rememberStoryClock()
    DesignFrame(background = solid(t.bg), darkSystemBars = t.dark) {
        Canvas(Modifier.at(-94, -330, 600, 600)) {
            drawCircle(
                Brush.radialGradient(
                    0f to t.glow,
                    0.7f to t.glow.copy(alpha = 0f),
                    center = center,
                    radius = size.width / 2f * 1.4142135f,
                ),
                radius = size.width / 2f,
            )
        }

        TopBar(t, onOpenThreads, onAccount)
        YourWords(t, clock)
        AgentAtWork(t, clock)
        Steps(t, clock)
        ReadyCard(t, clock, onBook, onOtherTimes)
        MessageBar(t, onAttach, onSpeak, onStop, onSend)
    }
}

@Composable
private fun FrameScope.TopBar(t: Palette, onOpenThreads: () -> Unit, onAccount: () -> Unit) {
    Row(
        Modifier.at(4, 36, DESIGN_W - 4 - 16, 56),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Box(
            Modifier.size(48.dp).clip(round(24)).tap(onOpenThreads, label = "Open threads"),
            contentAlignment = Alignment.Center,
        ) { Svg(Icons.menu, Modifier.size(22.dp), color = t.ink) }
        Column(Modifier.weight(1f)) {
            T("Goa trip", css(16, 20, 600, t.ink))
            T(t.greeting, css(12, 16, color = t.sub))
        }
        Box(
            Modifier.size(36.dp).clip(round(18)).background(t.slip).tap(onAccount, label = "Your account"),
            contentAlignment = Alignment.Center,
        ) { T("A", css(14, 14 * 1.171875f, 700, t.slipText, align = TextAlign.Center)) }
    }
}

/** The canvas's `.rise`: fades and lifts in once, 700 ms, with the springy curve. */
private fun Modifier.rise(clock: StoryClock, delayMs: Int): Modifier = this.graphicsLayer {
    val ms = clock.elapsed() ?: return@graphicsLayer
    val f = ((ms - delayMs) / 700f).coerceIn(0f, 1f)
    val e = Ease.pop.transform(f)
    alpha = e.coerceIn(0f, 1f)
    translationY = (16f * (1f - e)).dp.toPx()
}

@Composable
private fun FrameScope.YourWords(t: Palette, clock: StoryClock) {
    Box(Modifier.at(0, 112, DESIGN_W - 20, 120)) {
        Column(
            Modifier.align(Alignment.TopEnd).widthIn(max = 290.dp).rise(clock, 0),
            horizontalAlignment = Alignment.End,
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            T(
                "Book my Goa trip for Friday. Train if it\u2019s under \u20B92,000, and a hotel near the beach.",
                css(15, 22, color = t.slipText),
                Modifier
                    .clip(round(22, 22, 6, 22))
                    .background(t.slip)
                    .padding(horizontal = 18.dp, vertical = 13.dp),
            )
            T("9:41", css(12, 16, color = t.sub))
        }
    }
}

@Composable
private fun FrameScope.AgentAtWork(t: Palette, clock: StoryClock) {
    Row(
        Modifier.at(20, 236, DESIGN_W - 40, 44),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Agent(
            clock,
            Modifier
                .size(44.dp)
                .graphicsLayer { translationY = clock.loop(3600, FLOAT, 0f).dp.toPx() }
                .semantics { contentDescription = "Your agent" },
        )
        T(
            buildAnnotatedString {
                append("Working on it ")
                withStyle(span(15, 400, t.sub).copy(fontFeatureSettings = "tnum")) { append("\u00B7 14 s") }
            },
            css(15, 20, 600, t.ink),
        )
    }
}

private class StepIcon(val doc: () -> SvgDoc, val bg: Color, val fg: Color)

@Composable
private fun FrameScope.Steps(t: Palette, clock: StoryClock) {
    Column(
        Modifier
            .atW(28, 300, DESIGN_W - 28 - 20)
            .drawBehind {
                // The thread line behind the icons: left 13, top 18, bottom 30, 1 px wide.
                val x = 13.dp.toPx()
                drawLine(t.line, Offset(x + 0.5f.dp.toPx(), 18.dp.toPx()), Offset(x + 0.5f.dp.toPx(), size.height - 30.dp.toPx()), 1.dp.toPx())
            },
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        DoneStep(t, StepIcon({ Icons.calendar }, Color(0xFFFDE3E0), Ink.red), "Checked your calendar", "0.8 s", "Friday is free from 6 AM")
        DoneStep(t, StepIcon({ Icons.ticket }, Color(0xFFFFF1D6), Color(0xFFB37A10)), "Found 6 trains", "2.1 s", "Cheapest is \u20B91,240 at 6:10 AM")
        Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Canvas(Modifier.size(28.dp).semantics { contentDescription = "Working now" }) {
                drawSvg(WORKING_MARK, animator = { node ->
                    when (node.cls) {
                        "spin" -> clock.phase(9000)?.let { SvgMotion(rotate = 360f * it, origin = node.box.center) }
                        "morph" -> clock.phase(4200)?.let { SvgMotion(path = morphPath(it)) }
                        else -> null
                    }
                })
            }
            Column(Modifier.weight(1f).padding(top = 3.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    T("Picking a hotel by the beach", css(15, 20, 600, t.ink), Modifier.weight(1f))
                    T("now", css(12, 20, 600, t.accent))
                }
                T(
                    "Two in Calangute are under \u20B94,000. Reading reviews before I pick one",
                    css(14, 21, color = t.sub, italic = true),
                    Modifier.typed { clock.loop(7000, LIVE, 1f) },
                )
            }
        }
    }
}

@Composable
private fun DoneStep(t: Palette, icon: StepIcon, title: String, time: String, detail: String) {
    Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
        Box(Modifier.size(28.dp).clip(round(9)).background(icon.bg), contentAlignment = Alignment.Center) {
            Svg(icon.doc(), Modifier.size(16.dp), color = icon.fg)
        }
        Column(Modifier.weight(1f).padding(top = 3.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                T(title, css(15, 20, 500, t.ink), Modifier.weight(1f))
                T(time, css(12, 20, color = t.sub, tabular = true))
            }
            T(detail, css(13, 18, color = t.sub))
        }
    }
}

@Composable
private fun FrameScope.ReadyCard(t: Palette, clock: StoryClock, onBook: () -> Unit, onOtherTimes: () -> Unit) {
    Column(
        Modifier
            .atW(20, 500, DESIGN_W - 40)
            .rise(clock, 200)
            .boxShadow(round(22), 12, 34, rgba(60, 40, 10, 0.10f))
            .clip(round(22))
            .background(t.card)
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(74.dp, 56.dp).clip(round(12)).background(Color(0xFFFFE3B8))) {
                Svg(BEACH_THUMB, Modifier.fillMaxSize())
            }
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                T("TRAIN \u00B7 READY TO BOOK", css(11, 14, 700, Ink.red, tracking = 1.2))
                T("Mumbai to Goa", css(17, 22, 600, t.ink))
                T("Friday, 6:10 AM \u00B7 \u20B91,240", css(13, 18, color = t.sub))
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Box(
                Modifier
                    .weight(1f)
                    .height(44.dp)
                    .squeeze(onOtherTimes, label = "Other times")
                    .clip(round(22))
                    .border(1.dp, t.line2, round(22)),
                contentAlignment = Alignment.Center,
            ) { T("Other times", css(14, 14 * 1.171875f, 600, t.ink)) }
            Box(
                Modifier
                    .weight(1f)
                    .height(44.dp)
                    .squeeze(onBook, label = "Book it")
                    .clip(round(22))
                    .background(t.slip),
                contentAlignment = Alignment.Center,
            ) { T("Book it", css(14, 14 * 1.171875f, 600, t.slipText)) }
        }
    }
}

@Composable
private fun FrameScope.MessageBar(
    t: Palette,
    onAttach: () -> Unit,
    onSpeak: () -> Unit,
    onStop: () -> Unit,
    onSend: (String) -> Unit,
) {
    var text by rememberSaveable { mutableStateOf("") }
    Row(
        Modifier
            .atBottom(16, 24, DESIGN_W - 32, 64)
            .boxShadow(round(32), 10, 30, rgba(60, 40, 10, 0.10f))
            .clip(round(32))
            .background(t.card)
            .padding(start = 4.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Box(Modifier.size(48.dp).clip(round(24)).tap(onAttach, label = "Add a file or photo"), contentAlignment = Alignment.Center) {
            Svg(Icons.plus, Modifier.size(22.dp), color = t.sub)
        }
        BasicTextField(
            value = text,
            onValueChange = { text = it },
            modifier = Modifier.weight(1f).semantics { contentDescription = "Message" },
            textStyle = css(16, 16 * 1.171875f, color = t.ink),
            singleLine = true,
            cursorBrush = SolidColor(t.ink),
            keyboardActions = KeyboardActions(onSend = {
                if (text.isNotBlank()) { onSend(text); text = "" }
            }),
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
            decorationBox = { inner ->
                Box {
                    if (text.isEmpty()) T("Add a thought while it works", css(16, 16 * 1.171875f, color = PLACEHOLDER), nowrap = true)
                    inner()
                }
            },
        )
        Box(Modifier.size(48.dp).clip(round(24)).tap(onSpeak, label = "Speak"), contentAlignment = Alignment.Center) {
            Svg(Icons.mic, Modifier.size(20.dp), color = t.sub)
        }
        Box(
            Modifier.size(52.dp).squeeze(onStop, label = "Stop the agent").clip(round(26)).background(t.slip),
            contentAlignment = Alignment.Center,
        ) { Box(Modifier.size(13.dp).clip(round(3)).background(t.slipText)) }
    }
}

/** Chrome's default placeholder grey, which is what the canvas shows. */
private val PLACEHOLDER = Color(0xFF757575)
