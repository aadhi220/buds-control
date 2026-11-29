# Buds Control

A lightweight replacement for the realme Link app, for **Windows** and **Android**. Tested with **realme Buds T310** (firmware 1.1.0.45). Other realme / OPPO / OnePlus buds that use the same protocol should mostly work.

## Features

- **Battery:** left, right and case, with a 24 h / 7 d history chart and a low-battery alert.
- **Noise control:** Off / Transparency / Noise cancelling, and which modes press-and-hold cycles through.
- **Sound:** Dynamic audio (Low / Mid / High sliders), EQ presets (Original, Deep Bass, Serenade, Clear Bass) and a 6-band custom EQ. Custom EQ slots can be created, renamed and deleted.
- **Volume enhancer, game mode, wind-noise reduction, dual-device connection.**
- **Touch controls:** per bud and gesture, including "Switch device".
- **Auto-pause:** a bud going into the case pauses the music, and taking it out resumes it.
- **Find my buds:** plays a loud tone.
- **Paired devices:** the list of devices the buds remember.
- **Reconnects automatically.** It's event-driven and uses no CPU while idle.
- **Updates in the app:** Settings → **Check for updates** downloads the newest release from GitHub and installs it after verifying its checksum. It never goes online on its own.

| | Windows | Android |
|---|---|---|
| Download | `BudsControl-<version>-windows-x64.exe` from [Releases](../../releases), a single file with nothing to install | `BudsControl-<version>-android.apk` from [Releases](../../releases), Android 12+ |
| Extras | Tray icon with battery tooltip and quick menu, start with Windows, pop-up alerts | Status notification, home-screen widget, quick-settings tile, profiles, launcher shortcuts, `budscontrol://` links and a broadcast for automation apps |
| Details | [rust/README.md](rust/README.md) | [android/README.md](android/README.md) |

## Use

**Windows:** pair the buds in Settings → Bluetooth, then run the downloaded exe. It offers to **install itself**: it puts itself in your Programs folder, adds a Start-menu entry and an uninstall entry in Settings → Apps. If an older version is installed, it offers to replace it. Choose **No** to just run it without installing. Closing the window keeps it in the tray.

**Android:** install the APK and allow Bluetooth and notifications. On Xiaomi / POCO / Redmi, also turn on **Autostart** for Buds Control so it keeps running after reboots and updates.

## Layout

| Folder / file | What |
|---|---|
| `rust/` | Windows app: Rust, Slint UI, Win32 / WinRT |
| `android/` | Android app: Kotlin, Jetpack Compose |
| `PROTOCOL.md` | The earbuds' control protocol, as far as it's been mapped |
| `docs/plans/` | Plans for later work |

Tests: `cargo test` in `rust/`, and `gradlew testDebugUnitTest` in `android/`. Both are built from frames recorded from the buds.

## Credits

Gadgetbridge's open-source support for OPPO/realme headphones documented the protocol this app builds on. BudsLink's OPPO/realme module helped name several commands.
