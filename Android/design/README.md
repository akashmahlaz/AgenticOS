# Story screens

The first screens of the Android agent app, built in Jetpack Compose to match the
design canvas ("Agent app main chat screen") one canvas pixel to one dp.

| Screen | Canvas artboard | Kotlin | Reference |
|---|---|---|---|
| Onboarding 1, morning: "Say it once." | Story1 | `ui/screens/onboarding/MorningScreen.kt` | `reference/onboarding-1-morning.png` |
| Onboarding 2, afternoon: "Live your day." | Story2 | `ui/screens/onboarding/AfternoonScreen.kt` | `reference/onboarding-2-afternoon.png` |
| Onboarding 3, night: sky lanterns | Story3Lanterns | `ui/screens/onboarding/NightScreen.kt` | `reference/onboarding-3-night.png` |
| Sign up: "Make yourself at home." | SignUpStory | `ui/screens/auth/AuthScreens.kt` | `reference/sign-up.png` |
| Log in: "Welcome home." | LogInStory | `ui/screens/auth/AuthScreens.kt` | `reference/log-in.png` |
| Main window (sky follows the time of day) | MainStory, MainStoryNight | `ui/screens/home/MainScreen.kt` | `reference/main-morning.png`, `reference/main-night.png` |
| App icon (adaptive, round, themed) | AppIcon | `res/drawable/ic_launcher_*.xml`, `res/mipmap-*` | `reference/app-icon.png` |

The reference PNGs are the canvas artboards rendered at 2x with motion off, which is the
finished still frame of each story.

## How the screens stay exact

- **One artboard, scaled whole.** `ui/kit/Frame.kt` lays every screen out on the canvas's
  412 x 915 artboard and scales it to the phone, text included (font scale pinned to 1).
  On phones with another shape the frame grows sideways or downwards: full-width bands
  stretch and bottom-anchored parts stay pinned to the bottom, as on the canvas.
- **Same fonts, same metrics.** Instrument Serif and Roboto Flex are bundled in
  `res/font` (SIL Open Font License, see `assets/licenses`). Roboto Flex's optical size
  follows the font size, as browsers do, and line height is split above and below the
  text the CSS way.
- **The canvas's own drawings.** Illustrations keep the canvas's SVG markup and
  `ui/kit/Svg.kt` draws it natively with Compose `Canvas`, path for path. Animated parts are
  found by their CSS class.
- **The canvas's own timing.** Every CSS `@keyframes` is copied into a `Track` with the same
  stops and timing functions (`ui/kit/Motion.kt`). Animated values are read only inside
  `graphicsLayer` and draw lambdas, so a frame redraws without recomposing.
- **Reduced motion.** With "Remove animations" on, every story shows its finished still
  frame, as the canvas does under `prefers-reduced-motion`.

## Checking a screen against the canvas

Open `ui/Previews.kt` in Android Studio: each preview is a still frame at 412 x 915. Put a
preview screenshot at 2x next to its reference PNG; they should match except for
anti-aliasing. On a phone, turn on "Remove animations" to see the still frames.

## Notes from the Android AI research (Dec 2026)

- **Android CLI and Android skills.** Google's `android` CLI (`android sdk install`,
  `android create`, `android emulator`, `android run`, `android docs`) and the
  [android/skills](https://github.com/android/skills) repo give coding agents current
  Android guidance. The edge-to-edge and Compose performance skills shaped this build.
- **Kotlin agents: Koog.** JetBrains' Koog (1.0, May 2026) is the Kotlin multiplatform
  agent framework (tools, streaming, MCP, switching models) and runs on Android. It fits
  the agent runtime behind the main window. Provider keys should stay on our server, not
  in the app.
- **On-device AI.** ML Kit GenAI (Prompt API, Agent API, Decisions, Embeddings) runs
  Gemini Nano through AICore for private, offline steps.
- **AppFunctions.** `androidx.appfunctions` lets an app expose actions ("send a message",
  "create a note") that agents can call without opening the UI. This is the official path
  toward the "control other apps" part of the plan.
