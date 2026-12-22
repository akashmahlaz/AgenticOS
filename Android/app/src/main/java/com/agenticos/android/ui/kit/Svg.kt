package com.agenticos.android.ui.kit

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.DrawTransform
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.vector.PathParser

/*
 * The illustrations on the canvas are small SVG drawings: the agent, the kite, the
 * house, the city at night, the icons. Instead of retracing each one by hand (and
 * drifting from the design), the screens keep the canvas's own SVG markup and this
 * file draws it natively with Compose's Canvas, path for path. Animated parts are
 * found by their CSS class, the same hooks the canvas animates.
 */

/** One parsed SVG element. Coordinates are in the element's own user space. */
class SvgNode internal constructor(
    val tag: String,
    val cls: String?,
    /** Which occurrence of [cls] this is, in document order (0-based). */
    val classIndex: Int,
    internal val attrs: Map<String, String>,
    val children: List<SvgNode>,
    internal val path: Path?,
    /** The element's fill box (CSS `transform-box: fill-box`), before its own transform. */
    val box: Rect,
    internal val ops: List<Op>,
    /** `animation-delay` from an inline style, in ms. */
    val delayMs: Int,
    /** `transform-origin` from an inline style, in user units, if any. */
    val origin: Offset?,
)

class SvgDoc internal constructor(val viewBox: Rect, val root: SvgNode)

/**
 * How an animated element moves this frame, like a CSS transform with an origin.
 * Order matches CSS `translate(...) rotate(...) scale(...)` around [origin].
 */
class SvgMotion(
    val dx: Float = 0f,
    val dy: Float = 0f,
    val rotate: Float = 0f,
    val sx: Float = 1f,
    val sy: Float = 1f,
    val alpha: Float = 1f,
    val origin: Offset = Offset.Zero,
    /** Replaces the element's outline this frame (used by the shape morph). */
    val path: Path? = null,
)

/** Returns how an element with a class moves, or null to leave it as drawn. */
typealias SvgAnimator = (SvgNode) -> SvgMotion?

@Composable
fun Svg(doc: SvgDoc, modifier: Modifier, color: Color = Color.Black, animator: SvgAnimator? = null) {
    Canvas(modifier) { drawSvg(doc, color, animator) }
}

fun DrawScope.drawSvg(doc: SvgDoc, color: Color = Color.Black, animator: SvgAnimator? = null) {
    val vb = doc.viewBox
    val sx = size.width / vb.width
    val sy = size.height / vb.height
    withTransform({
        scale(sx, sy, Offset.Zero)
        translate(-vb.left, -vb.top)
    }) {
        drawNode(doc.root, Paint.ROOT.copy(current = color), animator)
    }
}

// ---------------------------------------------------------------- parsing

private val TAG = Regex("""<(/?)([a-zA-Z]+)((?:\s+[\w:-]+\s*=\s*"[^"]*")*)\s*(/?)>""")
private val ATTR = Regex("""([\w:-]+)\s*=\s*"([^"]*)"""")
private val SKIP = setOf("defs", "clipPath", "radialGradient", "linearGradient", "stop", "title", "desc")

fun parseSvg(markup: String): SvgDoc {
    val counters = HashMap<String, Int>()

    class Open(val tag: String, val attrs: Map<String, String>) {
        val kids = ArrayList<SvgNode>()
    }

    val stack = ArrayList<Open>()
    var root: SvgNode? = null
    var skipDepth = 0

    for (m in TAG.findAll(markup)) {
        val closing = m.groupValues[1] == "/"
        val tag = m.groupValues[2]
        val selfClosing = m.groupValues[4] == "/"
        if (tag in SKIP) {
            if (closing) skipDepth-- else if (!selfClosing) skipDepth++
            continue
        }
        if (skipDepth > 0) continue
        if (closing) {
            val open = stack.removeAt(stack.lastIndex)
            val node = build(open.tag, open.attrs, open.kids, counters)
            if (stack.isEmpty()) root = node else stack.last().kids += node
            continue
        }
        val attrs = ATTR.findAll(m.groupValues[3]).associate { it.groupValues[1] to it.groupValues[2] }
        if (selfClosing) {
            val node = build(tag, attrs, emptyList(), counters)
            if (stack.isEmpty()) root = node else stack.last().kids += node
        } else {
            stack += Open(tag, attrs)
        }
    }
    val r = requireNotNull(root) { "No <svg> element" }
    val vbStr = r.attrs["viewBox"]
    val vb = if (vbStr != null) {
        val n = numbers(vbStr)
        Rect(n[0], n[1], n[0] + n[2], n[1] + n[3])
    } else {
        Rect(0f, 0f, num(r.attrs["width"]) ?: 0f, num(r.attrs["height"]) ?: 0f)
    }
    return SvgDoc(vb, r)
}

private fun build(tag: String, attrs: Map<String, String>, kids: List<SvgNode>, counters: HashMap<String, Int>): SvgNode {
    val style = parseStyle(attrs["style"])
    val cls = attrs["class"]?.trim()?.split(Regex("\\s+"))?.firstOrNull()
    val index = if (cls != null) counters.getOrDefault(cls, 0).also { counters[cls] = it + 1 } else 0
    val path = shapePath(tag, attrs)
    val box = when {
        path != null -> path.getBounds()
        kids.isNotEmpty() -> kids.map { mapRect(it.ops, it.box) }.reduce { a, b -> union(a, b) }
        else -> Rect.Zero
    }
    val delay = style["animation-delay"]?.let { seconds(it) } ?: 0
    val origin = style["transform-origin"]?.let { o ->
        val n = numbers(o.replace("px", ""))
        if (n.size >= 2) Offset(n[0], n[1]) else null
    }
    return SvgNode(tag, cls, index, attrs, kids, path, box, parseTransform(attrs["transform"]), delay, origin)
}

private fun shapePath(tag: String, a: Map<String, String>): Path? = when (tag) {
    "path" -> a["d"]?.let { PathParser().parsePathString(it).toPath() }
    "rect" -> {
        val x = num(a["x"]) ?: 0f
        val y = num(a["y"]) ?: 0f
        val w = num(a["width"]) ?: 0f
        val h = num(a["height"]) ?: 0f
        val rx = num(a["rx"]) ?: num(a["ry"]) ?: 0f
        val ry = num(a["ry"]) ?: rx
        Path().apply {
            if (rx > 0f || ry > 0f) addRoundRect(RoundRect(x, y, x + w, y + h, CornerRadius(rx, ry)))
            else addRect(Rect(x, y, x + w, y + h))
        }
    }
    "circle" -> {
        val cx = num(a["cx"]) ?: 0f
        val cy = num(a["cy"]) ?: 0f
        val r = num(a["r"]) ?: 0f
        Path().apply { addOval(Rect(cx - r, cy - r, cx + r, cy + r)) }
    }
    "ellipse" -> {
        val cx = num(a["cx"]) ?: 0f
        val cy = num(a["cy"]) ?: 0f
        val rx = num(a["rx"]) ?: 0f
        val ry = num(a["ry"]) ?: 0f
        Path().apply { addOval(Rect(cx - rx, cy - ry, cx + rx, cy + ry)) }
    }
    "line" -> Path().apply {
        moveTo(num(a["x1"]) ?: 0f, num(a["y1"]) ?: 0f)
        lineTo(num(a["x2"]) ?: 0f, num(a["y2"]) ?: 0f)
    }
    "polyline", "polygon" -> {
        val n = numbers(a["points"] ?: "")
        Path().apply {
            var i = 0
            while (i + 1 < n.size) {
                if (i == 0) moveTo(n[0], n[1]) else lineTo(n[i], n[i + 1])
                i += 2
            }
            if (tag == "polygon") close()
        }
    }
    else -> null
}

internal sealed class Op {
    class Translate(val x: Float, val y: Float) : Op()
    class Scale(val x: Float, val y: Float) : Op()
    class Rotate(val deg: Float, val cx: Float, val cy: Float) : Op()
}

private val TRANSFORM = Regex("""(translate|scale|rotate)\(([^)]*)\)""")

private fun parseTransform(s: String?): List<Op> {
    if (s.isNullOrBlank()) return emptyList()
    return TRANSFORM.findAll(s).map { m ->
        val n = numbers(m.groupValues[2])
        when (m.groupValues[1]) {
            "translate" -> Op.Translate(n.getOrElse(0) { 0f }, n.getOrElse(1) { 0f })
            "scale" -> Op.Scale(n.getOrElse(0) { 1f }, n.getOrElse(1) { n.getOrElse(0) { 1f } })
            else -> Op.Rotate(n.getOrElse(0) { 0f }, n.getOrElse(1) { 0f }, n.getOrElse(2) { 0f })
        }
    }.toList()
}

private fun union(a: Rect, b: Rect) =
    Rect(minOf(a.left, b.left), minOf(a.top, b.top), maxOf(a.right, b.right), maxOf(a.bottom, b.bottom))

private fun mapRect(ops: List<Op>, r: Rect): Rect {
    var out = r
    for (op in ops.asReversed()) {
        out = when (op) {
            is Op.Translate -> out.translate(op.x, op.y)
            is Op.Scale -> Rect(out.left * op.x, out.top * op.y, out.right * op.x, out.bottom * op.y)
            is Op.Rotate -> out // rotation is not used for fill boxes on the canvas
        }
    }
    return out
}

private fun parseStyle(s: String?): Map<String, String> =
    s?.split(';')?.mapNotNull { part ->
        val i = part.indexOf(':')
        if (i < 0) null else part.substring(0, i).trim() to part.substring(i + 1).trim()
    }?.toMap() ?: emptyMap()

private val NUM = Regex("""-?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?""")

private fun numbers(s: String): List<Float> = NUM.findAll(s).map { it.value.toFloat() }.toList()

private fun num(s: String?): Float? = s?.let { NUM.find(it)?.value?.toFloat() }

private fun seconds(s: String): Int {
    val v = num(s) ?: return 0
    return if (s.trim().endsWith("ms")) v.toInt() else (v * 1000f).toInt()
}

// ---------------------------------------------------------------- drawing

private data class Paint(
    val fill: Color?,
    val stroke: Color?,
    val strokeWidth: Float,
    val cap: StrokeCap,
    val join: StrokeJoin,
    val dash: FloatArray?,
    val current: Color,
    val alpha: Float,
) {
    companion object {
        val ROOT = Paint(Color.Black, null, 1f, StrokeCap.Butt, StrokeJoin.Miter, null, Color.Black, 1f)
    }
}

private fun Paint.inherit(a: Map<String, String>): Paint {
    if (a.isEmpty()) return this
    val cur = a["color"]?.let { parseColor(it, current) } ?: current
    fun paint(key: String, prev: Color?): Color? = when (val v = a[key]) {
        null -> prev
        "none" -> null
        else -> parseColor(v, cur)
    }
    return Paint(
        fill = paint("fill", fill),
        stroke = paint("stroke", stroke),
        strokeWidth = num(a["stroke-width"]) ?: strokeWidth,
        cap = when (a["stroke-linecap"]) {
            null -> cap
            "round" -> StrokeCap.Round
            "square" -> StrokeCap.Square
            else -> StrokeCap.Butt
        },
        join = when (a["stroke-linejoin"]) {
            null -> join
            "round" -> StrokeJoin.Round
            "bevel" -> StrokeJoin.Bevel
            else -> StrokeJoin.Miter
        },
        dash = a["stroke-dasharray"]?.let { if (it == "none") null else numbers(it).toFloatArray() } ?: dash,
        current = cur,
        alpha = alpha * (num(a["opacity"]) ?: 1f),
    )
}

private fun parseColor(v: String, current: Color): Color? {
    val s = v.trim()
    if (s == "currentColor") return current
    if (s.startsWith("#")) {
        val hex = s.substring(1)
        val full = if (hex.length == 3) hex.map { "$it$it" }.joinToString("") else hex
        return Color(0xFF000000 or full.toLong(16))
    }
    if (s.startsWith("rgba(") || s.startsWith("rgb(")) {
        val n = numbers(s)
        return Color(n[0].toInt(), n[1].toInt(), n[2].toInt(), ((n.getOrElse(3) { 1f }) * 255f + 0.5f).toInt())
    }
    return when (s) {
        "white" -> Color.White
        "black" -> Color.Black
        else -> null // url(#gradient) and anything else the screens do not use
    }
}

private fun DrawTransform.apply(op: Op) {
    when (op) {
        is Op.Translate -> translate(op.x, op.y)
        is Op.Scale -> scale(op.x, op.y, Offset.Zero)
        is Op.Rotate -> rotate(op.deg, Offset(op.cx, op.cy))
    }
}

private fun DrawScope.drawNode(n: SvgNode, parent: Paint, animator: SvgAnimator?) {
    val p = parent.inherit(n.attrs)
    val motion = if (n.cls != null && animator != null) animator(n) else null
    val alpha = p.alpha * (motion?.alpha ?: 1f)
    if (alpha <= 0f) return
    val paint = p.copy(alpha = alpha)
    withTransform({
        n.ops.forEach { apply(it) }
        if (motion != null) {
            val o = motion.origin
            translate(o.x + motion.dx, o.y + motion.dy)
            if (motion.rotate != 0f) rotate(motion.rotate, Offset.Zero)
            if (motion.sx != 1f || motion.sy != 1f) scale(motion.sx, motion.sy, Offset.Zero)
            translate(-o.x, -o.y)
        }
    }) {
        val path = motion?.path ?: n.path
        if (path != null) {
            val fillOpacity = num(n.attrs["fill-opacity"]) ?: 1f
            val strokeOpacity = num(n.attrs["stroke-opacity"]) ?: 1f
            paint.fill?.let { drawPath(path, it, alpha = paint.alpha * fillOpacity, style = Fill) }
            paint.stroke?.let {
                drawPath(
                    path, it, alpha = paint.alpha * strokeOpacity,
                    style = Stroke(
                        width = paint.strokeWidth,
                        cap = paint.cap,
                        join = paint.join,
                        pathEffect = paint.dash?.let { d -> PathEffect.dashPathEffect(d) },
                    ),
                )
            }
        }
        val kidPaint = paint.copy(alpha = paint.alpha) // children inherit the multiplied opacity
        n.children.forEach { drawNode(it, kidPaint, animator) }
    }
}
