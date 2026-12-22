package com.agenticos.android.ui.kit

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/**
 * CSS `clip-path: inset(0 X% 0 0)`: shows the left [shown] fraction of the element,
 * which is how the canvas "types" text in. [shown] is read at draw time.
 */
fun Modifier.typed(shown: () -> Float): Modifier = this.drawWithContent {
    val f = shown()
    if (f >= 1f) drawContent() else if (f > 0f) clipRect(right = size.width * f) { this@drawWithContent.drawContent() }
}

/** The text link at the top right ("Skip", "Log in", "Sign up"): top 40, right 12, 48 tall. */
@Composable
fun FrameScope.TopLink(text: String, color: Color, onClick: () -> Unit) {
    Box(Modifier.at(0, 40, DESIGN_W, 48)) {
        Box(
            Modifier
                .align(Alignment.CenterEnd)
                .padding(end = 12.dp)
                .height(48.dp)
                .tap(onClick)
                .padding(horizontal = 12.dp),
            contentAlignment = Alignment.Center,
        ) {
            T(text, css(14, 20, 600, color))
        }
    }
}

/** The step dots: one long dash for the current step. */
@Composable
fun StepDots(step: Int, current: Color, other: Color, modifier: Modifier) {
    Row(
        modifier.semantics { contentDescription = "Step ${step + 1} of 3" },
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        repeat(3) { i ->
            Box(
                Modifier
                    .size(if (i == step) 22.dp else 8.dp, 8.dp)
                    .clip(round(4))
                    .background(if (i == step) current else other),
            )
        }
    }
}

/** The round "Next" button at the bottom right: 64 x 64, right 24, bottom 24. */
@Composable
fun FrameScope.NextButton(onClick: () -> Unit) {
    Box(
        Modifier
            .atBottom(DESIGN_W - 24 - 64, 24, 64, 64)
            .squeeze(onClick, label = "Next")
            .clip(round(32))
            .background(Ink.ink),
        contentAlignment = Alignment.Center,
    ) {
        Svg(Icons.arrowRight, Modifier.size(24.dp), color = Ink.cream)
    }
}

/** A text and an arrow centred in a pill, as in "Create account" and "Get started". */
@Composable
fun LabelArrow(text: String, color: Color, size: Int = 17) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        T(text, css(size, 24, 600, color))
        Spacer(Modifier.width(10.dp))
        Svg(Icons.arrowRight, Modifier.size(20.dp), color = color)
    }
}
