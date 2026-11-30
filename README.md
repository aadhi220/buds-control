# Buds Control

A lightweight replacement for the realme Link app, for **Windows** and **Android**. Tested with **realme Buds T310** (firmware 1.1.0.45). Other realme / OPPO / OnePlus buds that use the same protocol should mostly work. To get yours fully supported, see [Request support for other buds](#request-support-for-other-buds).

## Features

- **Battery:** left, right and case, with a 24 h / 7 d history chart and a low-battery alert.
- **Noise control:** Off / Transparency / Noise cancelling, and which modes press-and-hold cycles through.
- **Sound:** Dynamic audio (Low / Mid / High sliders), EQ presets (Original, Deep Bass, Serenade, Clear Bass) and a 6-band custom EQ. Custom EQ slots can be created, renamed and deleted.
- **Volume enhancer, game mode, wind-noise reduction, dual-device connection.**
- **Touch controls:** per bud and gesture, including "Switch device".
- **Auto-pause:** a bud going into the case pauses the music, and taking it out resumes it.
- **Find my buds:** plays a loud tone.
- **Paired devices:** the list of devices the buds remember.
- **Choose your buds:** on first start, a list of the paired buds, with the ones connected right now at the top. Switch any time in Settings → **Change buds**.
- **Device report** for buds that aren't tested yet, to request support (see below).
- **Reconnects automatically.** It's event-driven and uses no CPU while idle.
- **Updates in the app:** Settings → **Check for updates** downloads the newest release from GitHub and installs it after verifying its checksum. It never goes online on its own.

| | Windows | Android |
|---|---|---|
| Download | `BudsControl-<version>-windows-x64.exe` from [Releases](../../releases), a single file with nothing to install | `BudsControl-<version>-android.apk` from [Releases](../../releases), Android 12+ |
| Extras | Tray icon with battery tooltip and quick menu, start with Windows, pop-up alerts | Status notification, home-screen widget, quick-settings tile, profiles, launcher shortcuts, `budscontrol://` links and a broadcast for automation apps |
| Details | [rust/README.md](rust/README.md) | [android/README.md](android/README.md) |

## Use

**Both:** on first start, pick your buds from the list. Buds connected right now are listed first.

**Windows:** pair the buds in Settings → Bluetooth, then run the downloaded exe. It offers to **install itself**: it puts itself in your Programs folder, adds a Start-menu entry and an uninstall entry in Settings → Apps. If an older version is installed, it offers to replace it. Choose **No** to just run it without installing. Closing the window keeps it in the tray.

**Android:** install the APK and allow Bluetooth and notifications. On Xiaomi / POCO / Redmi, also turn on **Autostart** for Buds Control so it keeps running after reboots and updates.

## Request support for other buds

Buds Control is tested with the realme Buds T310. Other realme, OPPO and OnePlus buds often use the same controls, so try yours first. To get them fully supported, open a request with what the app can learn from your buds. There are two parts. The first takes a minute; the second helps most with features the T310 doesn't have.

### 1. Device report (in the app)

1. Connect your buds and open Buds Control. Pick them in the list (tick **Show all paired devices** if you renamed them).
2. Go to **Settings → Support for new buds → Create device report**. It takes up to a minute.
3. Press **Open a request** (on Android you can also **Share** it). The report is copied for you: paste it into the form.

The report only *reads* from the buds; it changes no settings. It leaves out Bluetooth addresses and device names, so it's safe to post. Check it before you send it anyway.

If Buds Control can't connect to your buds at all, skip this part and say so in the request.

### 2. Bluetooth log from the official app (Android)

The report shows what the buds *have*. To learn how to *change* a setting the T310 doesn't have (say, noise-cancelling levels), we need to see what the official app sends. Android can record this in a "Bluetooth HCI snoop log". Only Android itself can turn this log on and read it, so Buds Control can't record it for you. It can open Developer options for you, though: **Settings → Support for new buds → Open Developer options**.

1. **Install the official app** for your buds (realme Link, or HeyMelody for OPPO and OnePlus) and connect the buds to it.
2. **Turn on Developer options:** Settings → About phone → tap **Build number** seven times. On Xiaomi, POCO and Redmi phones, tap **OS version** instead.
3. **Turn on the log:** Settings → System → Developer options → **Enable Bluetooth HCI snoop log** → **Enabled** (not "Filtered").
4. **Restart Bluetooth:** turn it off and on again. Some phones need a restart before the log starts.
5. **Use the features**, slowly, one at a time. Write down what you did, in order: for example "noise cancelling: on, off, transparency; EQ: Bass boost, Balanced". Keep it short: a few minutes is plenty.
6. **Get the log**, one of two ways:
   - **On the phone:** Developer options → **Take bug report** → **Full report**. When it's ready, share the zip to your files. Open it and find `btsnoop_hci.log`, usually in `FS/data/misc/bluetooth/logs/`.
   - **With a PC and adb:** run `adb bugreport bugreport.zip` and find the same file inside.
7. **Turn the log off again** in Developer options. It records all Bluetooth traffic while it's on.
8. **Attach only `btsnoop_hci.log`** to the request, plus your list from step 5.

> **Privacy:** never attach the whole bug report. It holds a lot of personal data, such as app lists, accounts and system logs. `btsnoop_hci.log` alone is enough, but it still contains the Bluetooth addresses of your phone and the devices it talked to, and anything else sent over Bluetooth while it was recording. Record only while using the buds. If you'd rather not post it publicly, say so in the request.

### 3. Open the request

[Open a "Support for new buds" request](https://github.com/aadhi220/buds-control/issues/new?template=new-buds.yml) and fill in the form: the model, the device report, what works and what doesn't, and the log if you made one.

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
