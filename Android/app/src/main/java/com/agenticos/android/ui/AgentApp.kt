package com.agenticos.android.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.runtime.Composable
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.runtime.toMutableStateList
import com.agenticos.android.ui.screens.auth.LogInScreen
import com.agenticos.android.ui.screens.auth.SignUpScreen
import com.agenticos.android.ui.screens.home.MainScreen
import com.agenticos.android.ui.screens.onboarding.AfternoonScreen
import com.agenticos.android.ui.screens.onboarding.MorningScreen
import com.agenticos.android.ui.screens.onboarding.NightScreen

private val StackSaver = listSaver<SnapshotStateList<Screen>, String>(
    save = { stack -> stack.map { it.name } },
    restore = { names -> names.map { Screen.valueOf(it) }.toMutableStateList() },
)

/** The screens, in the order the canvas links them. */
enum class Screen { Morning, Afternoon, Night, SignUp, LogIn, Main }

/**
 * The app's flow: three onboarding stories, then sign-up or log-in, then the main
 * window. Back goes to the previous screen. Sign-in itself is not wired yet: the
 * buttons only move between screens.
 */
@Composable
fun AgentApp() {
    val stack = rememberSaveable(saver = StackSaver) { mutableListOf(Screen.Morning).toMutableStateList() }
    fun go(s: Screen) { stack.add(s) }
    fun swap(s: Screen) { stack[stack.lastIndex] = s }
    fun home() { stack.clear(); stack.add(Screen.Main) }

    BackHandler(enabled = stack.size > 1) { stack.removeAt(stack.lastIndex) }

    AnimatedContent(
        targetState = stack.last(),
        transitionSpec = { fadeIn(tween(300)) togetherWith fadeOut(tween(300)) },
        label = "screens",
    ) { screen ->
        when (screen) {
            Screen.Morning -> MorningScreen(onNext = { go(Screen.Afternoon) }, onSkip = { go(Screen.SignUp) })
            Screen.Afternoon -> AfternoonScreen(onNext = { go(Screen.Night) }, onSkip = { go(Screen.SignUp) })
            Screen.Night -> NightScreen(onGetStarted = { go(Screen.SignUp) }, onLogIn = { go(Screen.LogIn) })
            Screen.SignUp -> SignUpScreen(
                onCreateAccount = { home() },
                onLogIn = { swap(Screen.LogIn) },
                onGoogle = {},
                onPasskey = {},
                onTerms = {},
                onPrivacy = {},
            )
            Screen.LogIn -> LogInScreen(
                onLogIn = { home() },
                onSignUp = { swap(Screen.SignUp) },
                onForgot = {},
                onGoogle = {},
                onPasskey = {},
            )
            Screen.Main -> MainScreen()
        }
    }
}
