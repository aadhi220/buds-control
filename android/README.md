# Buds Control (Android)

A small Android replacement for realme Link: a ~2 MB APK, Kotlin and Jetpack Compose, with no accounts or ads. It only goes online when you tap **Check for updates**. Tested on Android 16 with realme Buds T310.

It has the same features as the PC apps: battery and in-ear status, noise control and the press-and-hold cycle, Dynamic audio sliders, EQ presets and custom EQ, Volume enhancer (with a hearing warning), touch controls, game mode, and dual-device connection.

## Build and install

Use Android Studio, or from this folder with Android Studio's bundled JDK:

```
set JAVA_HOME=C:\Program Files\Android\Android Studio\jbr
gradlew assembleRelease
adb install -r app\build\outputs\apk\release\app-release.apk
```

The release build is minified and signed with the release key from `android/signing.properties`, which is git-ignored; the key itself lives outside the repo. Without that file the build falls back to the debug key. Updates only install over an app signed with the same key.

On POCO/Xiaomi phones, turn on **Install via USB** in Developer options before running `adb install`.

Run the protocol tests (frames recorded from the buds):

```
gradlew testDebugUnitTest
```

## How it works

| File | Purpose |
|---|---|
| `Protocol.kt` | Frame encoding/decoding, command codes, parsers. Has no Android code. |
| `BudsLink.kt` | RFCOMM link to the buds, request/response, keepalive, reconnect, state as a `StateFlow` |
| `MainActivity.kt` | Compose UI (Material 3, follows your wallpaper colours and dark mode) |

The link is event-driven. It wakes when the buds connect to the phone (ACL broadcast), when you send a command, or for a keepalive after 30 s of silence. A reader thread blocks on the socket. **Connect** opens the link even when the buds aren't playing audio from the phone.

### In the background

- **Notification:** a foreground service (`BudsService.kt`, type `connectedDevice`) keeps the link while the app is closed. It shows a quiet notification with the noise mode and battery (`L 80% · R 60%`), plus **Switch noise mode** and **Stop** buttons. The notification only updates when what it shows changes. **Stop** disconnects and removes it, and opening the app starts it again.
- **Quick-settings tile:** "Noise control" (`AncTileService.kt`) shows the current mode and steps through the same modes as the buds' press-and-hold cycle. Add it from the quick-settings edit screen.
- **After a reboot:** the service starts on its own (`BootReceiver`).

Permissions: Bluetooth (to talk to the buds), notifications (for the status notification), and internet + "install apps" used only by **Check for updates**.

Protocol reference: `../PROTOCOL.md`.

## Auto-pause

Putting a bud in the case pauses what's playing on the phone; taking it out within 10 minutes resumes it. If both buds went into the case, it stays paused unless "Also resume after both buds were in the case" is on. This runs in the background service.

On first start, pick your buds from the list of paired devices (connected ones first). Settings → **Change buds** switches later. Settings → **Support for new buds** makes a read-only device report to share, and opens Developer options for the Bluetooth log (see the main README).

On Xiaomi / POCO / Redmi phones, turn on **Autostart** for Buds Control (Settings → Apps → Buds Control). Without it, HyperOS stops the app from restarting its service after a reboot or an update.

## Widget, profiles and automation

- **Widget:** "Buds Control" shows battery and the noise mode. Tap the mode to switch it.
- **Profiles:** save the current noise mode, EQ and game mode under a name, then apply it in one tap. Each profile also appears in the launcher icon's long-press menu.
- **Low battery:** a notification when a bud drops to 15%.

### Commands

Everything outside the app uses one small command language:

| Command | Does |
|---|---|
| `anc/on`, `anc/transparency`, `anc/off`, `anc/cycle` | Noise control |
| `eq/original`, `eq/deep-bass`, `eq/serenade`, `eq/clear-bass`, `eq/custom` | EQ preset (turns Dynamic audio off) |
| `dynamic/on`, `dynamic/off`, `game/on`, `game/off`, `wind/on`, `wind/off` | Toggles |
| `profile/<name>` | Apply a saved profile |

You can send a command three ways:
- **Deep link:** open `budscontrol://anc/on` from a browser, NFC tag, or an assistant that can open links.
- **Broadcast**, for Tasker, MacroDroid or Routines: action `com.budscontrol.app.COMMAND`, string extra `command` = `anc/on`, package `com.budscontrol.app`.
  ```
  adb shell am broadcast -a com.budscontrol.app.COMMAND --es command profile/Commute -n com.budscontrol.app/.AutomationReceiver
  ```
- **Launcher shortcuts:** long-press the app icon for the noise modes and your profiles.

Gemini can't call third-party apps directly yet: Android AppFunctions is in a limited preview. Until then, the shortcuts and deep links are the way in. Gemini and Google can open shortcuts and links, and an automation app can bridge a voice command to a broadcast.
