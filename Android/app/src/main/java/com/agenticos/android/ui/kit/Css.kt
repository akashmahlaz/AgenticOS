package com.agenticos.android.ui.kit

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.dropShadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.agenticos.android.ui.theme.Fonts

// ---------- Colors used across the screens ----------

object Ink {
    val ink = Color(0xFF17161A)
    val sec = Color(0xFF48454D)
    val muted = Color(0xFF75717A)
    val blue = Color(0xFF2B44C4)
    val amber = Color(0xFFF2B233)
    val red = Color(0xFFE8573D)
    val cream = Color(0xFFFBF6EF)
    val dot = Color(0xFFCFC9C1)
    val white = Color(0xFFFFFFFF)
}

/** `rgba(r,g,b,a)` from the canvas. */
fun rgba(r: Int, g: Int, b: Int, a: Float): Color = Color(r, g, b, (a * 255f + 0.5f).toInt())

// ---------- Shapes ----------

fun round(r: Number) = RoundedCornerShape(r.toFloat().dp)

fun round(tl: Number, tr: Number, br: Number, bl: Number) =
    RoundedCornerShape(tl.toFloat().dp, tr.toFloat().dp, br.toFloat().dp, bl.toFloat().dp)

/** CSS elliptical corners: `border-radius: tlx trx brx blx / tly try bry bly`. */
class EllipseCornerShape(
    private val tl: Pair<Float, Float>,
    private val tr: Pair<Float, Float>,
    private val br: Pair<Float, Float>,
    private val bl: Pair<Float, Float>,
) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        fun c(p: Pair<Float, Float>) = with(density) { CornerRadius(p.first.dp.toPx(), p.second.dp.toPx()) }
        return Outline.Rounded(RoundRect(0f, 0f, size.width, size.height, c(tl), c(tr), c(br), c(bl)))
    }
}

/** A path shape in canvas units, scaled to the element's size. */
class PathShape(private val build: Path.(Size) -> Unit) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline =
        Outline.Generic(Path().apply { build(size) })
}

// ---------- Shadows ----------

/**
 * CSS `box-shadow: x y blur spread color`. Compose's [dropShadow] draws the same kind of
 * shadow (no light source, no layer), so the values are copied straight from the canvas.
 */
fun Modifier.boxShadow(shape: Shape, y: Number, blur: Number, color: Color, x: Number = 0, spread: Number = 0): Modifier =
    this.dropShadow(
        shape,
        Shadow(
            radius = blur.toFloat().dp,
            color = color,
            spread = spread.toFloat().dp,
            offset = DpOffset(x.toFloat().dp, y.toFloat().dp),
        ),
    )

// ---------- Text ----------

/** A text style that sets line height the way CSS does (half-leading above and below). */
fun css(
    size: Number,
    line: Number,
    weight: Int = 400,
    color: Color = Ink.ink,
    serif: Boolean = false,
    italic: Boolean = false,
    tracking: Number = 0,
    align: TextAlign = TextAlign.Start,
    tabular: Boolean = false,
): TextStyle {
    val s = size.toFloat()
    return TextStyle(
        color = color,
        fontFamily = if (serif) Fonts.serif else Fonts.flex(s, weight),
        fontWeight = FontWeight(weight),
        fontStyle = if (italic) FontStyle.Italic else FontStyle.Normal,
        fontSize = s.sp,
        lineHeight = line.toFloat().sp,
        letterSpacing = tracking.toFloat().sp,
        textAlign = align,
        fontFeatureSettings = if (tabular) "tnum" else null,
        lineHeightStyle = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None),
    )
}

/** An inline `<span>` or `<i>` inside a text run. */
fun span(
    size: Number,
    weight: Int = 400,
    color: Color = Color.Unspecified,
    serif: Boolean = false,
    italic: Boolean = false,
    underline: Boolean = false,
): SpanStyle = SpanStyle(
    color = color,
    fontFamily = if (serif) Fonts.serif else Fonts.flex(size.toFloat(), weight),
    fontWeight = FontWeight(weight),
    fontStyle = if (italic) FontStyle.Italic else FontStyle.Normal,
    textDecoration = if (underline) TextDecoration.Underline else null,
)

@Composable
fun T(text: String, style: TextStyle, modifier: Modifier = Modifier, nowrap: Boolean = false) {
    BasicText(text, modifier, style, softWrap = !nowrap, maxLines = if (nowrap) 1 else Int.MAX_VALUE, overflow = TextOverflow.Visible)
}

@Composable
fun T(text: AnnotatedString, style: TextStyle, modifier: Modifier = Modifier, nowrap: Boolean = false) {
    BasicText(text, modifier, style, softWrap = !nowrap, maxLines = if (nowrap) 1 else Int.MAX_VALUE, overflow = TextOverflow.Visible)
}

// ---------- Press feedback ----------

/**
 * The canvas's `.fs` buttons: a tap squeezes the button to 94% with a little bounce.
 * No ripple, as on the canvas.
 */
@Composable
fun Modifier.squeeze(onClick: () -> Unit, label: String? = null, role: Role = Role.Button): Modifier {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val s by animateFloatAsState(if (pressed) 0.94f else 1f, tween(350, easing = Ease.press), label = "press")
    return this
        .graphicsLayer { scaleX = s; scaleY = s }
        .clickable(source, indication = null, onClickLabel = label, role = role, onClick = onClick)
}

/** A plain tappable area with no visual change (links like "Skip"). */
@Composable
fun Modifier.tap(onClick: () -> Unit, label: String? = null, role: Role = Role.Button): Modifier {
    val source = remember { MutableInteractionSource() }
    return this.clickable(source, indication = null, onClickLabel = label, role = role, onClick = onClick)
}
