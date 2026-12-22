package com.agenticos.android.ui.kit

/** The line icons from the canvas (24 x 24, drawn in the current color). */
object Icons {
    private fun icon(width: Float, body: String, extra: String = "") =
        parseSvg(
            """<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="$width" """ +
                """stroke-linecap="round" $extra>$body</svg>""",
        )

    private const val JOIN = """stroke-linejoin="round""""

    val arrowRight by lazy { icon(1.8f, """<path d="M5 12h14M13 6l6 6-6 6"/>""", JOIN) }
    val arrowUp by lazy { icon(2f, """<path d="M12 19V5M6 11l6-6 6 6"/>""", JOIN) }
    val check22 by lazy { icon(2.2f, """<path d="M5 12l5 5 9-10"/>""", JOIN) }
    val check24 by lazy { icon(2.4f, """<path d="M5 12l5 5 9-10"/>""", JOIN) }
    val mic by lazy { icon(1.8f, """<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3"/>""") }
    val person by lazy { icon(1.8f, """<circle cx="12" cy="8" r="4"/><path d="M4 21c1.5-4 4.5-6 8-6s6.5 2 8 6"/>""") }
    val mail by lazy { icon(1.8f, """<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M3 7l9 6 9-6"/>""", JOIN) }
    val key by lazy { icon(1.8f, """<circle cx="8" cy="12" r="4"/><path d="M12 12h9M18 12v3M21 12v2"/>""", JOIN) }
    val menu by lazy { icon(1.8f, """<path d="M4 9h16M4 15h10"/>""") }
    val plus by lazy { icon(1.8f, """<path d="M12 5v14M5 12h14"/>""") }
    val calendar by lazy { icon(1.9f, """<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4"/>""", JOIN) }
    val ticket by lazy {
        icon(1.9f, """<path d="M3 8a2 2 0 0 0 0 4v4h18v-4a2 2 0 0 0 0-4V5H3z"/><path d="M14 5v11" stroke-dasharray="2 2"/>""", JOIN)
    }
}
