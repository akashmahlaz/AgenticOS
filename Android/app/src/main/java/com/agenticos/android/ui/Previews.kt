package com.agenticos.android.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.tooling.preview.Preview
import com.agenticos.android.ui.kit.LocalReduceMotion
import com.agenticos.android.ui.screens.auth.LogInScreen
import com.agenticos.android.ui.screens.auth.SignUpScreen
import com.agenticos.android.ui.screens.home.MainScreen
import com.agenticos.android.ui.screens.home.TimeOfDay
import com.agenticos.android.ui.screens.onboarding.AfternoonScreen
import com.agenticos.android.ui.screens.onboarding.MorningScreen
import com.agenticos.android.ui.screens.onboarding.NightScreen

/*
 * Still frames of every screen at the canvas artboard size (412 x 915), with motion
 * off, which is the frame the canvas shows under prefers-reduced-motion. Compare
 * them with the reference renders in Android/design/reference.
 */

@Composable
private fun Still(content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalReduceMotion provides true) { content() }

@Preview(name = "Onboarding 1 · Morning", widthDp = 412, heightDp = 915)
@Composable
private fun MorningPreview() = Still { MorningScreen(onNext = {}, onSkip = {}) }

@Preview(name = "Onboarding 2 · Afternoon", widthDp = 412, heightDp = 915)
@Composable
private fun AfternoonPreview() = Still { AfternoonScreen(onNext = {}, onSkip = {}) }

@Preview(name = "Onboarding 3 · Night", widthDp = 412, heightDp = 915)
@Composable
private fun NightPreview() = Still { NightScreen(onGetStarted = {}, onLogIn = {}) }

@Preview(name = "Sign up", widthDp = 412, heightDp = 915)
@Composable
private fun SignUpPreview() = Still {
    SignUpScreen(onCreateAccount = {}, onLogIn = {}, onGoogle = {}, onPasskey = {}, onTerms = {}, onPrivacy = {})
}

@Preview(name = "Log in", widthDp = 412, heightDp = 915)
@Composable
private fun LogInPreview() = Still {
    LogInScreen(onLogIn = {}, onSignUp = {}, onForgot = {}, onGoogle = {}, onPasskey = {})
}

@Preview(name = "Main · Morning", widthDp = 412, heightDp = 915)
@Composable
private fun MainMorningPreview() = Still { MainScreen(timeOfDay = TimeOfDay.Morning) }

@Preview(name = "Main · Night", widthDp = 412, heightDp = 915)
@Composable
private fun MainNightPreview() = Still { MainScreen(timeOfDay = TimeOfDay.Night) }
