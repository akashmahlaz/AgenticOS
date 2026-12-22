package com.agenticos.android.ui.screens.auth

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.agenticos.android.ui.kit.Agent
import com.agenticos.android.ui.kit.DESIGN_W
import com.agenticos.android.ui.kit.DesignFrame
import com.agenticos.android.ui.kit.Ease
import com.agenticos.android.ui.kit.FrameScope
import com.agenticos.android.ui.kit.Ink
import com.agenticos.android.ui.kit.StoryClock
import com.agenticos.android.ui.kit.Svg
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
import com.agenticos.android.ui.kit.tap

// ------------------------------------------------------------------ sign-up

/*
 * Sign up, "Make yourself at home." (canvas: SignUpStory). One loop is 11 seconds:
 * your name goes on the nameplate, a letter drops in, the key turns, you tap Create
 * account, the door swings open and the agent waves from inside.
 */

private const val SIGN_UP_LOOP = 11000

private val TYPE_NAME = Track(Ease.linear, 0 to 0, 3 to 0, 15 to 1, 96 to 1, 100 to 0)
private val TYPE_MAIL_UP = Track(Ease.linear, 0 to 0, 22 to 0, 36 to 1, 96 to 1, 100 to 0)
private val TYPE_PASS_UP = Track(Ease.steps(8), 0 to 0, 50 to 0, 60 to 1, 96 to 1, 100 to 0)
private val PRESS_UP = Track(Ease.ease, 0 to 1, 74 to 1, 77 to 0.96, 80 to 1, 100 to 1)
private val DOOR_UP = Track(Ease.pop, 0 to 0, 78 to 0, 86 to -72, 94 to -72, 100 to 0)
private val WAVE_Y = Track(Ease.easeInOut, 0 to 0, 84 to 0, 87 to -14, 90 to 0, 93 to -8, 96 to 0, 100 to 0)
private val WAVE_R = Track(Ease.easeInOut, 0 to 0, 84 to 0, 87 to -8, 90 to 8, 93 to -6, 96 to 0, 100 to 0)

@Composable
fun SignUpScreen(
    onCreateAccount: () -> Unit,
    onLogIn: () -> Unit,
    onGoogle: () -> Unit,
    onPasskey: () -> Unit,
    onTerms: () -> Unit,
    onPrivacy: () -> Unit,
) {
    val clock = rememberStoryClock()
    val form = remember { AuthForm() }
    DesignFrame(background = solid(Ink.cream), darkSystemBars = false) {
        TopGlow()
        TopLink("Log in", Ink.sec, onLogIn)
        Headline("Make yourself ", "at home.")

        WallAndLight()
        Box(
            Modifier
                .at(174, 330, 64, 64)
                .graphicsLayer {
                    val p = clock.phase(SIGN_UP_LOOP)
                    if (p != null) { translationY = WAVE_Y[p].dp.toPx(); rotationZ = WAVE_R[p] }
                }
                .semantics { contentDescription = "Your agent" },
        ) { Agent(clock, Modifier.fillMaxSize()) }
        Door { clock.loop(SIGN_UP_LOOP, DOOR_UP, 0f) }

        val shownName = if (form.demo) "Akashdeep" else form.name.trim().substringBefore(' ').ifEmpty { " " }
        Porch(shownName) { if (form.demo) clock.loop(SIGN_UP_LOOP, TYPE_NAME, 1f) else 1f }
        Letter(clock, SIGN_UP_LOOP)
        TurningKey(clock, SIGN_UP_LOOP, start = 60, hold = 74, gone = 78)
        KeyholeStepDiya(clock)

        StoryField(form, FieldKind.Name, 470, { clock.loop(SIGN_UP_LOOP, TYPE_NAME, 1f) }, form.name) { form.name = it }
        StoryField(form, FieldKind.Email, 534, { clock.loop(SIGN_UP_LOOP, TYPE_MAIL_UP, 1f) }, form.email) { form.email = it }
        StoryField(form, FieldKind.Password, 598, { clock.loop(SIGN_UP_LOOP, TYPE_PASS_UP, 1f) }, form.password) { form.password = it }

        MainButton("Create account", 672, { if (form.demo) clock.loop(SIGN_UP_LOOP, PRESS_UP, 1f) else 1f }, onCreateAccount)
        OtherWays(748, onGoogle, onPasskey)

        T(
            buildAnnotatedString {
                append("By continuing you agree to the ")
                withLink(LinkAnnotation.Clickable("terms", TextLinkStyles(LINK)) { onTerms() }) { append("Terms") }
                append(" and ")
                withLink(LinkAnnotation.Clickable("privacy", TextLinkStyles(LINK)) { onPrivacy() }) { append("Privacy Policy") }
                append(".")
            },
            css(12, 18, color = Ink.muted, align = TextAlign.Center),
            Modifier.atBottom(24, 22, DESIGN_W - 48, 18),
        )
    }
}

private val LINK = SpanStyle(color = Ink.sec, textDecoration = TextDecoration.Underline)

// ------------------------------------------------------------------ log-in

/*
 * Log in, "Welcome home." (canvas: LogInStory). One loop is 10 seconds: your email
 * goes in, the bell rings, the key turns, the door opens, the agent jumps up and the
 * notes it kept for you fan out.
 */

private const val LOG_IN_LOOP = 10000

private val TYPE_MAIL_IN = Track(Ease.linear, 0 to 0, 4 to 0, 18 to 1, 96 to 1, 100 to 0)
private val TYPE_PASS_IN = Track(Ease.steps(8), 0 to 0, 30 to 0, 40 to 1, 96 to 1, 100 to 0)
private val BELL = Track(Ease.ease, 0 to 0, 18 to 0, 20 to 16, 22 to -14, 24 to 10, 26 to 0, 100 to 0)
private val RING_A = Track(Ease.easeOut, 0 to 0, 18 to 0, 21 to 1, 28 to 0, 100 to 0)
private val RING_S = Track(Ease.easeOut, 0 to 0.8, 18 to 0.8, 28 to 1.3, 100 to 1.3)
private val PRESS_IN = Track(Ease.ease, 0 to 1, 52 to 1, 55 to 0.96, 58 to 1, 100 to 1)
private val DOOR_IN = Track(Ease.pop, 0 to 0, 56 to 0, 64 to -72, 94 to -72, 100 to 0)
private val JUMP_Y = Track(Ease.easeInOut, 0 to 0, 62 to 0, 66 to -22, 70 to 0, 73 to -10, 76 to 0, 100 to 0)
private val JUMP_SX = Track(Ease.easeInOut, 0 to 1, 62 to 1, 66 to 1.06, 70 to 0.96, 73 to 1, 100 to 1)
private val JUMP_SY = Track(Ease.easeInOut, 0 to 1, 62 to 1, 66 to 0.94, 70 to 1.04, 73 to 1, 100 to 1)

private val BELL_SVG by lazy {
    parseSvg(
        """<svg viewBox="0 0 24 24"><path d="M12 3a5 5 0 0 0-5 5v4l-2 3h14l-2-3V8a5 5 0 0 0-5-5z" fill="#D9A441"/>""" +
            """<circle cx="12" cy="18" r="2" fill="#B5862E"/></svg>""",
    )
}
private val RING_SVG by lazy {
    parseSvg(
        """<svg viewBox="0 0 40 40"><path d="M6 14 Q2 20 6 26 M34 14 Q38 20 34 26" fill="none" stroke="#D9A441" """ +
            """stroke-width="2" stroke-linecap="round"/></svg>""",
    )
}

private class Note(val text: String, val left: Int, val top: Int, start: Int, angle: Float) {
    val a = Track(Ease.pop, 0 to 0, start to 0, start + 5 to 1, 93 to 1, 98 to 0, 100 to 0)
    val y = Track(Ease.pop, 0 to 20, start to 20, start + 5 to 0, 100 to 0)
    val r = Track(Ease.pop, 0 to 0, start to 0, start + 5 to angle, 93 to angle, 100 to 0)
}

private val NOTES = listOf(
    Note("Rohan replied", 150, 398, 72, -6f),
    Note("1 thing needs you", 156, 368, 77, 4f),
    Note("2 jobs done", 162, 338, 82, -2f),
)

@Composable
fun LogInScreen(
    onLogIn: () -> Unit,
    onSignUp: () -> Unit,
    onForgot: () -> Unit,
    onGoogle: () -> Unit,
    onPasskey: () -> Unit,
) {
    val clock = rememberStoryClock()
    val form = remember { AuthForm() }
    DesignFrame(background = solid(Ink.cream), darkSystemBars = false) {
        TopGlow()
        TopLink("Sign up", Ink.sec, onSignUp)
        Headline("Welcome ", "home.")

        WallAndLight()
        Box(
            Modifier
                .at(174, 330, 64, 64)
                .graphicsLayer {
                    val p = clock.phase(LOG_IN_LOOP)
                    if (p != null) { translationY = JUMP_Y[p].dp.toPx(); scaleX = JUMP_SX[p]; scaleY = JUMP_SY[p] }
                }
                .semantics { contentDescription = "Your agent" },
        ) { Agent(clock, Modifier.fillMaxSize()) }
        NOTES.forEach { KeptNote(clock, it) }
        Door { clock.loop(LOG_IN_LOOP, DOOR_IN, 0f) }

        Porch("Akashdeep") { 1f }
        Svg(
            BELL_SVG,
            Modifier
                .at(290, 262, 26, 26)
                .graphicsLayer {
                    transformOrigin = TransformOrigin(0.5f, 0.1f)
                    rotationZ = clock.loop(LOG_IN_LOOP, BELL, 0f)
                },
        )
        Svg(
            RING_SVG,
            Modifier
                .at(283, 255, 40, 40)
                .graphicsLayer {
                    val p = clock.phase(LOG_IN_LOOP)
                    alpha = if (p == null) 0f else RING_A[p]
                    val s = if (p == null) 1f else RING_S[p]
                    scaleX = s; scaleY = s
                },
        )
        TurningKey(clock, LOG_IN_LOOP, start = 40, hold = 52, gone = 55)
        KeyholeStepDiya(clock)

        StoryField(form, FieldKind.Email, 470, { clock.loop(LOG_IN_LOOP, TYPE_MAIL_IN, 1f) }, form.email) { form.email = it }
        StoryField(form, FieldKind.Password, 534, { clock.loop(LOG_IN_LOOP, TYPE_PASS_IN, 1f) }, form.password) { form.password = it }

        // "Forgot password?": right 24, top 596, 40 tall, 4 px side padding.
        Box(Modifier.at(0, 596, DESIGN_W, 40)) {
            Box(
                Modifier
                    .align(Alignment.CenterEnd)
                    .padding(end = 24.dp)
                    .height(40.dp)
                    .tap(onForgot)
                    .padding(horizontal = 4.dp),
                contentAlignment = Alignment.Center,
            ) { T("Forgot password?", css(14, 20, 600, Ink.blue)) }
        }

        MainButton("Log in", 648, { if (form.demo) clock.loop(LOG_IN_LOOP, PRESS_IN, 1f) else 1f }, onLogIn)
        OtherWays(726, onGoogle, onPasskey)
        T(
            "Your agent kept working while you were away.",
            css(13, 18, color = Ink.muted, align = TextAlign.Center),
            Modifier.atBottom(24, 26, DESIGN_W - 48, 18),
        )
    }
}

@Composable
private fun FrameScope.KeptNote(clock: StoryClock, n: Note) {
    Box(
        Modifier
            .at(n.left, n.top)
            .width(112.dp)
            .graphicsLayer {
                val p = clock.phase(LOG_IN_LOOP)
                if (p == null) {
                    alpha = 0f
                } else {
                    alpha = n.a[p]; translationY = n.y[p].dp.toPx(); rotationZ = n.r[p]
                }
            }
            .boxShadow(round(8), 4, 12, rgba(120, 80, 20, 0.18f))
            .clip(round(8))
            .background(Color.White)
            .padding(horizontal = 8.dp, vertical = 5.dp),
    ) { T(n.text, css(10, 13, 600)) }
}

// ------------------------------------------------------------------ shared

@Composable
private fun FrameScope.Headline(plain: String, italic: String) {
    T(
        buildAnnotatedString {
            append(plain)
            withStyle(span(38, serif = true, italic = true, color = Ink.blue)) { append(italic) }
        },
        css(38, 44, serif = true, tracking = -1),
        Modifier.atW(24, 88, DESIGN_W - 48),
    )
}
