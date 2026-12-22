package com.agenticos.android

import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.CompositionLocalProvider
import com.agenticos.android.ui.AgentApp
import com.agenticos.android.ui.kit.LocalReduceMotion

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // The screens draw behind the status and navigation bars, like the canvas.
        enableEdgeToEdge()
        // "Remove animations" in accessibility settings sets this scale to 0.
        val reduceMotion = Settings.Global.getFloat(contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
        setContent {
            CompositionLocalProvider(LocalReduceMotion provides reduceMotion) {
                AgentApp()
            }
        }
    }
}
