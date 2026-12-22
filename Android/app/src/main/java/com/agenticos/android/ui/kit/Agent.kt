package com.agenticos.android.ui.kit

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path

/** The agent's body: a soft cookie shape (48 x 48 units), copied from the canvas. */
const val COOKIE =
    "M24.0 4.6 L26.8 2.8 L29.4 3.8 L31.1 6.9 L32.6 9.1 L35.3 9.3 L38.8 9.2 L41.0 11.0 L40.8 14.3 L40.0 17.4 " +
        "L41.2 19.4 L44.0 21.4 L45.6 24.0 L44.0 26.6 L41.2 28.6 L40.0 30.6 L40.8 33.7 L41.0 37.0 L38.8 38.8 " +
        "L35.3 38.7 L32.6 38.9 L31.1 41.1 L29.4 44.2 L26.8 45.2 L24.0 43.4 L21.7 41.2 L19.4 41.2 L16.3 42.7 " +
        "L13.2 42.7 L11.7 40.0 L11.4 36.6 L10.3 34.5 L7.2 33.7 L4.2 32.2 L3.8 29.4 L5.6 26.4 L6.8 24.0 " +
        "L5.6 21.6 L3.8 18.6 L4.2 15.8 L7.2 14.3 L10.3 13.5 L11.4 11.4 L11.7 8.0 L13.2 5.3 L16.3 5.3 " +
        "L19.4 6.8 L21.7 6.8 Z"

/** The same body as a clover and as a puffy flower; the "working" mark morphs through them. */
const val CLOVER =
    "M24.0 2.2 L26.7 3.8 L28.5 7.1 L30.1 9.2 L32.7 8.9 L36.4 7.9 L39.4 8.6 L40.1 11.6 L39.1 15.3 L38.8 17.9 " +
        "L40.9 19.5 L44.2 21.3 L45.8 24.0 L44.2 26.7 L40.9 28.5 L38.8 30.1 L39.1 32.7 L40.1 36.4 L39.4 39.4 " +
        "L36.4 40.1 L32.7 39.1 L30.1 38.8 L28.5 40.9 L26.7 44.2 L24.0 45.8 L21.3 44.2 L19.5 40.9 L17.9 38.8 " +
        "L15.3 39.1 L11.6 40.1 L8.6 39.4 L7.9 36.4 L8.9 32.7 L9.2 30.1 L7.1 28.5 L3.8 26.7 L2.2 24.0 " +
        "L3.8 21.3 L7.1 19.5 L9.2 17.9 L8.9 15.3 L7.9 11.6 L8.6 8.6 L11.6 7.9 L15.3 8.9 L17.9 9.2 " +
        "L19.5 7.1 L21.3 3.8 Z"

const val FLOWER =
    "M24.0 11.7 L25.7 11.2 L27.8 9.9 L30.5 8.3 L33.6 7.3 L36.7 7.4 L39.2 8.8 L40.6 11.3 L40.7 14.4 L39.7 17.5 " +
        "L38.1 20.2 L36.8 22.3 L36.3 24.0 L36.8 25.7 L38.1 27.8 L39.7 30.5 L40.7 33.6 L40.6 36.7 L39.2 39.2 " +
        "L36.7 40.6 L33.6 40.7 L30.5 39.7 L27.8 38.1 L25.7 36.8 L24.0 36.3 L22.3 36.8 L20.2 38.1 L17.5 39.7 " +
        "L14.4 40.7 L11.3 40.6 L8.8 39.2 L7.4 36.7 L7.3 33.6 L8.3 30.5 L9.9 27.8 L11.2 25.7 L11.7 24.0 " +
        "L11.2 22.3 L9.9 20.2 L8.3 17.5 L7.3 14.4 L7.4 11.3 L8.8 8.8 L11.3 7.4 L14.4 7.3 L17.5 8.3 " +
        "L20.2 9.9 L22.3 11.2 Z"

val AgentAwake: SvgDoc by lazy {
    parseSvg(
        """<svg viewBox="0 0 48 48"><path d="$COOKIE" fill="#2B44C4"/>""" +
            """<ellipse cx="13" cy="30" rx="3" ry="1.8" fill="#F6A1B0" opacity="0.7"/>""" +
            """<ellipse cx="35" cy="30" rx="3" ry="1.8" fill="#F6A1B0" opacity="0.7"/>""" +
            """<g class="eyes"><ellipse cx="18" cy="22" rx="4" ry="4.6" fill="#FFFFFF"/>""" +
            """<ellipse cx="30" cy="22" rx="4" ry="4.6" fill="#FFFFFF"/>""" +
            """<circle cx="19" cy="23" r="2.1" fill="#17161A"/><circle cx="31" cy="23" r="2.1" fill="#17161A"/></g>""" +
            """<path d="M21 31 Q24 35 27 31" fill="none" stroke="#FFFFFF" stroke-width="1.6" stroke-linecap="round"/></svg>""",
    )
}

val AgentAsleep: SvgDoc by lazy {
    parseSvg(
        """<svg viewBox="0 0 48 48"><path d="$COOKIE" fill="#2B44C4"/>""" +
            """<ellipse cx="13" cy="30" rx="3" ry="1.8" fill="#F6A1B0" opacity="0.7"/>""" +
            """<ellipse cx="35" cy="30" rx="3" ry="1.8" fill="#F6A1B0" opacity="0.7"/>""" +
            """<path d="M15 23 Q18 26 21 23" fill="none" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round"/>""" +
            """<path d="M27 23 Q30 26 33 23" fill="none" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round"/>""" +
            """<path d="M21 31 Q24 32 27 31" fill="none" stroke="#FFFFFF" stroke-width="1.6" stroke-linecap="round"/></svg>""",
    )
}

private val BLINK = Track(Ease.easeInOut, 0 to 1, 44 to 1, 46 to 0.1, 48 to 1, 100 to 1)

/** The blink every awake agent does: eyes squeeze to 10% every 4 s. */
fun StoryClock.blinkAnimator(): SvgAnimator = { node ->
    if (node.cls == "eyes") {
        val s = loop(4000, BLINK, 1f)
        if (s == 1f) null else SvgMotion(sy = s, origin = node.box.center)
    } else {
        null
    }
}

/** The agent, drawn natively at any size, blinking unless the screen is still. */
@Composable
fun Agent(clock: StoryClock, modifier: Modifier, asleep: Boolean = false) {
    val anim = clock.blinkAnimator()
    Canvas(modifier) { drawSvg(if (asleep) AgentAsleep else AgentAwake, animator = anim) }
}

// ---------------------------------------------------------------- the morph

private fun points(d: String): FloatArray {
    val n = Regex("""-?\d+\.?\d*""").findAll(d).map { it.value.toFloat() }.toList()
    return n.toFloatArray()
}

private val P_COOKIE by lazy { points(COOKIE) }
private val P_CLOVER by lazy { points(CLOVER) }
private val P_FLOWER by lazy { points(FLOWER) }

/**
 * The CSS `d: path(...)` morph cookie -> clover -> flower -> cookie. All three outlines
 * have the same 48 points, so the browser blends point by point; this does the same.
 */
fun morphPath(p: Float): Path {
    val (a, b, f) = when {
        p < 1f / 3f -> Triple(P_COOKIE, P_CLOVER, Ease.pop.transform(p * 3f))
        p < 2f / 3f -> Triple(P_CLOVER, P_FLOWER, Ease.pop.transform((p - 1f / 3f) * 3f))
        else -> Triple(P_FLOWER, P_COOKIE, Ease.pop.transform((p - 2f / 3f) * 3f))
    }
    val path = Path()
    var i = 0
    while (i + 1 < a.size) {
        val x = a[i] + (b[i] - a[i]) * f
        val y = a[i + 1] + (b[i + 1] - a[i + 1]) * f
        if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
        i += 2
    }
    path.close()
    return path
}

/** Rotation pivot helper for full-turn spins around a fill box. */
fun spin(p: Float, origin: Offset) = SvgMotion(rotate = 360f * p, origin = origin)
