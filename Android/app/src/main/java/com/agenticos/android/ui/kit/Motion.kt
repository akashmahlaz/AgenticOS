package com.agenticos.android.ui.kit

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.State
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameMillis
import kotlin.math.floor

/**
 * True when the person turned animations off (Settings > Accessibility > Remove animations).
 * Every story screen then shows its finished, still frame, exactly like the canvas does
 * under `prefers-reduced-motion: reduce`.
 */
val LocalReduceMotion = staticCompositionLocalOf { false }

/** The timing functions the canvas uses, so every keyframe moves exactly like the CSS. */
object Ease {
    val linear: Easing = LinearEasing
    val ease: Easing = CubicBezierEasing(0.25f, 0.1f, 0.25f, 1f)
    val easeIn: Easing = CubicBezierEasing(0.42f, 0f, 1f, 1f)
    val easeOut: Easing = CubicBezierEasing(0f, 0f, 0.58f, 1f)
    val easeInOut: Easing = CubicBezierEasing(0.42f, 0f, 0.58f, 1f)

    /** The springy "pop" used for cards, chips and the agent. */
    val pop: Easing = CubicBezierEasing(0.38f, 1.21f, 0.22f, 1f)

    /** The slow rise used by the night lanterns and the letter. */
    val glide: Easing = CubicBezierEasing(0.33f, 0f, 0.25f, 1f)

    /** The press bounce on buttons (`.fs:active`). */
    val press: Easing = CubicBezierEasing(0.42f, 1.67f, 0.21f, 0.9f)

    /** CSS `steps(n)` (jump-end). */
    fun steps(n: Int): Easing = Easing { floor(it * n) / n }
}

/**
 * One CSS keyframe track for one property. [stops] are (percent, value) pairs in order.
 * Like CSS, the timing function applies to each segment between two stops.
 */
@Stable
class Track(private val ease: Easing, vararg stops: Pair<Number, Number>) {
    private val at = FloatArray(stops.size) { stops[it].first.toFloat() / 100f }
    private val v = FloatArray(stops.size) { stops[it].second.toFloat() }

    operator fun get(p: Float): Float {
        if (p <= at.first()) return v.first()
        if (p >= at.last()) return v.last()
        var i = 1
        while (at[i] < p) i++
        val a = at[i - 1]
        val b = at[i]
        if (b <= a) return v[i]
        val f = ease.transform((p - a) / (b - a))
        return v[i - 1] + (v[i] - v[i - 1]) * f
    }
}

/**
 * A screen's story clock in milliseconds since the screen appeared, or null when
 * motion is reduced. Read it only inside draw or graphicsLayer lambdas so a tick
 * redraws without recomposing.
 */
@Stable
class StoryClock internal constructor(private val ms: State<Long>, val still: Boolean) {
    /** Progress 0..1 through a loop of [periodMs], or null when the screen is still. */
    fun phase(periodMs: Int, delayMs: Int = 0): Float? {
        if (still) return null
        val t = ms.value - delayMs
        if (t < 0) return null
        return (t % periodMs).toFloat() / periodMs
    }

    /** Like [phase] but for `animation-direction: alternate`. */
    fun phaseAlternate(periodMs: Int, delayMs: Int = 0): Float? {
        if (still) return null
        val t = ms.value - delayMs
        if (t < 0) return null
        val lap = t / periodMs
        val f = (t % periodMs).toFloat() / periodMs
        return if (lap % 2 == 0L) f else 1f - f
    }

    /** Milliseconds since start, for one-shot entrances; null when still. */
    fun elapsed(): Long? = if (still) null else ms.value
}

@Composable
fun rememberStoryClock(): StoryClock {
    val still = LocalReduceMotion.current
    val ms = remember { mutableLongStateOf(0L) }
    if (!still) {
        LaunchedEffect(Unit) {
            val start = withFrameMillis { it }
            while (true) withFrameMillis { ms.longValue = it - start }
        }
    }
    return remember(still) { StoryClock(ms, still) }
}

/** A value that follows [track] on a loop, or [base] (the inline CSS style) when still. */
fun StoryClock.loop(periodMs: Int, track: Track, base: Float, delayMs: Int = 0): Float =
    phase(periodMs, delayMs)?.let { track[it] } ?: base
