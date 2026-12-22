package com.agenticos.android.ui.theme

import android.os.Build
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import com.agenticos.android.R

/**
 * The two typefaces of the design, bundled so they render the same on every phone:
 * Instrument Serif for headlines and Roboto Flex (variable) for everything else.
 * Both are under the SIL Open Font License (see assets/licenses).
 */
object Fonts {
    val serif: FontFamily = FontFamily(
        Font(R.font.instrument_serif_regular, FontWeight.Normal, FontStyle.Normal),
        Font(R.font.instrument_serif_italic, FontWeight.Normal, FontStyle.Italic),
    )

    private val flexCache = HashMap<Long, FontFamily>()

    /**
     * Roboto Flex at a given size and weight. Browsers set Roboto Flex's optical size
     * to the font size automatically (`font-optical-sizing: auto`), so this does the same
     * to match the canvas: opsz = size, wdth = 100, wght = weight.
     */
    @OptIn(ExperimentalTextApi::class)
    fun flex(size: Float, weight: Int): FontFamily {
        val key = (size.toBits().toLong() shl 16) or weight.toLong()
        return flexCache.getOrPut(key) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                FontFamily(
                    Font(
                        R.font.roboto_flex,
                        FontWeight(weight),
                        FontStyle.Normal,
                        variationSettings = FontVariation.Settings(
                            FontVariation.weight(weight),
                            FontVariation.width(100f),
                            FontVariation.Setting("opsz", size.coerceIn(8f, 144f)),
                        ),
                    ),
                )
            } else {
                // Variable fonts need Android 8; older phones get the default instance.
                FontFamily(Font(R.font.roboto_flex, FontWeight(weight), FontStyle.Normal))
            }
        }
    }
}
