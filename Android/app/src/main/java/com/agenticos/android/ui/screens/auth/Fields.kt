package com.agenticos.android.ui.screens.auth

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.agenticos.android.ui.kit.DESIGN_W
import com.agenticos.android.ui.kit.FrameScope
import com.agenticos.android.ui.kit.Icons
import com.agenticos.android.ui.kit.Ink
import com.agenticos.android.ui.kit.LabelArrow
import com.agenticos.android.ui.kit.SvgDoc
import com.agenticos.android.ui.kit.Svg
import com.agenticos.android.ui.kit.T
import com.agenticos.android.ui.kit.boxShadow
import com.agenticos.android.ui.kit.css
import com.agenticos.android.ui.kit.rgba
import com.agenticos.android.ui.kit.round
import com.agenticos.android.ui.kit.squeeze
import com.agenticos.android.ui.kit.tap
import com.agenticos.android.ui.kit.typed
import androidx.compose.ui.graphics.graphicsLayer

/** Roboto Flex `line-height: normal`. */
private const val NORMAL = 1.171875f

/**
 * The form on both screens. Until you touch a field, the story plays: the canvas's
 * sample details type themselves in. The first tap stops the story and the fields
 * become ordinary text fields with your own details.
 */
class AuthForm {
    var demo by mutableStateOf(true)
    var name by mutableStateOf("")
    var email by mutableStateOf("")
    var password by mutableStateOf("")
}

enum class FieldKind(val icon: () -> SvgDoc, val label: String, val sample: String) {
    Name({ Icons.person }, "Your name", "Akashdeep Singh"),
    Email({ Icons.mail }, "Email", "akash@example.com"),
    Password({ Icons.key }, "Password", "\u25CF".repeat(8)),
}

/** One white pill field: left 24, right 24, 54 tall, icon then text. */
@Composable
fun FrameScope.StoryField(
    form: AuthForm,
    kind: FieldKind,
    top: Int,
    shown: () -> Float,
    value: String,
    onValueChange: (String) -> Unit,
) {
    val focus = remember { FocusRequester() }
    var wantFocus by remember { mutableStateOf(false) }
    Row(
        Modifier
            .at(24, top, DESIGN_W - 48, 54)
            .boxShadow(round(27), 6, 20, rgba(120, 80, 20, 0.08f))
            .clip(round(27))
            .background(Color.White)
            .tap({ if (form.demo) form.demo = false; wantFocus = true }, label = kind.label, role = Role.Button)
            .padding(start = 16.dp, end = 18.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Svg(kind.icon(), Modifier.size(20.dp), color = Ink.muted)
        val isPassword = kind == FieldKind.Password
        val style = css(16, 22, tracking = if (isPassword) 3 else 0)
        Box(Modifier.weight(1f).height(22.dp)) {
            if (form.demo) {
                T(kind.sample, style, Modifier.typed(shown), nowrap = true)
            } else {
                BasicTextField(
                    value = value,
                    onValueChange = onValueChange,
                    modifier = Modifier
                        .fillMaxWidth()
                        .focusRequester(focus)
                        .onFocusChanged { if (it.isFocused) wantFocus = false },
                    textStyle = style,
                    singleLine = true,
                    cursorBrush = SolidColor(Ink.blue),
                    visualTransformation = if (isPassword) PasswordVisualTransformation('\u25CF') else VisualTransformation.None,
                    keyboardOptions = when (kind) {
                        FieldKind.Name -> KeyboardOptions(capitalization = KeyboardCapitalization.Words)
                        FieldKind.Email -> KeyboardOptions(keyboardType = KeyboardType.Email)
                        FieldKind.Password -> KeyboardOptions(keyboardType = KeyboardType.Password)
                    },
                    decorationBox = { inner ->
                        if (value.isEmpty()) T(kind.label, css(16, 22, color = Ink.muted), nowrap = true)
                        inner()
                    },
                )
                if (wantFocus) LaunchedEffect(Unit) { focus.requestFocus() }
            }
        }
    }
}

/** The big dark button ("Create account", "Log in"); [press] is the story's own tap, read at draw time. */
@Composable
fun FrameScope.MainButton(text: String, top: Int, press: () -> Float, onClick: () -> Unit) {
    Box(
        Modifier
            .at(24, top, DESIGN_W - 48, 58)
            .graphicsLayer { val s = press(); scaleX = s; scaleY = s }
            .squeeze(onClick, label = text)
            .clip(round(29))
            .background(Ink.ink),
        contentAlignment = Alignment.Center,
    ) {
        LabelArrow(text, Ink.cream)
    }
}

/** "or continue with" and the Google and Passkey buttons. */
@Composable
fun FrameScope.OtherWays(top: Int, onGoogle: () -> Unit, onPasskey: () -> Unit) {
    Column(Modifier.atW(24, top, DESIGN_W - 48), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        T("or continue with", css(12, 16, color = Ink.muted, align = TextAlign.Center), Modifier.fillMaxWidth())
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            AltButton("Google", null, Modifier.weight(1f), onGoogle)
            AltButton("Passkey", Icons.key, Modifier.weight(1f), onPasskey)
        }
    }
}

@Composable
private fun AltButton(text: String, icon: SvgDoc?, modifier: Modifier, onClick: () -> Unit) {
    Row(
        modifier
            .height(46.dp)
            .squeeze(onClick, label = text)
            .clip(round(23))
            .background(rgba(255, 255, 255, 0.7f))
            .border(1.dp, Color(0xFFE2D3BF), round(23)),
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) Svg(icon, Modifier.size(20.dp), color = Ink.ink)
        T(text, css(14, 14 * NORMAL, 600))
    }
}
