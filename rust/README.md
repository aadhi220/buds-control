# Buds Control (Rust)

A native Windows build of Buds Control. It's a single `.exe` that needs nothing installed and has the same features as the Python app: battery, noise control, sound (Dynamic audio, EQ presets, custom EQ, Volume enhancer), touch controls, game mode and dual-device connection.

## Build

```
cargo build --release
```

The exe is `target\release\buds-control.exe`. Copy it anywhere and run it.

Run the tests (they use frames recorded from a realme Buds T310):

```
cargo test
```

## Layout

| File | Purpose |
|---|---|
| `src/protocol.rs` | Frame encoding/decoding, command codes, parsers. Has no platform code. |
| `src/winbt.rs` | Windows: paired devices (`bthprops`), RFCOMM socket by service UUID (Winsock) |
| `src/client.rs` | Link threads: discovery, request/response, keepalive, reconnect, state |
| `src/main.rs` | Wires the state into the window and the window's callbacks back to the buds |
| `ui/app.slint` | The window (Slint, software renderer, Fluent style; follows Windows dark mode and accent colour) |

**Installing:** the exe installs itself, so there's no separate installer.
- **Run from anywhere else** (Downloads, the desktop): it offers to install into `%LOCALAPPDATA%\Programs\Buds Control`, or to update the copy there if that's older. It closes the running copy, adds a Start-menu shortcut and a per-user **Settings → Apps** entry (no admin rights), then starts the installed copy.
- **Same or newer version already installed:** it simply opens that copy.
- **Command-line options:** `--install` (install or update without asking), `--portable` (never offer to install), `--uninstall` (remove the app, the shortcut, the Apps entry and "start with Windows"; settings and battery history are kept), plus `--yes` to skip the confirmation. `BUDS_INSTALL_DIR` changes the install folder (used by tests).

**Tray:** closing the window keeps the app running in the notification area.
- **Tooltip:** battery levels.
- **Right-click menu:** noise mode, Find my buds, Start with Windows, Quit.
- **Low battery:** a pop-up when a bud drops to 15%.
- **Start with Windows:** starts hidden in the tray (`--tray`).
- **Opening it again:** brings the running copy to the front.

**Auto-pause:** putting a bud in the case pauses whatever is playing on this PC; taking it out again (within 10 minutes) resumes it. If both buds went into the case, it stays paused unless "Also resume after both buds were in the case" is on. The T310 has no in-ear sensor, so the case is the signal. It's reported instantly, so no polling is needed.

**Choosing buds:** on first start the window lists the paired buds, connected ones first, and saves the choice as `device=<address>` in `%APPDATA%\BudsControl\settings.txt`. Settings → **Change buds** switches. Users of earlier versions (who already have battery history) keep their buds without being asked.

**Device report:** Settings → **Support for new buds** sends read-only queries (`0100`–`0130`, `0200`) once each and shows the replies as hex, with Bluetooth addresses and the remembered-devices list left out. Code in `src/report.rs`.

**Updates:** Settings → **Check for updates** reads the latest GitHub release, downloads the exe and `SHA256SUMS.txt`, and installs only if the checksum matches. It renames the running exe to `.exe.old`, puts the new one in place and restarts. It uses WinHTTP and BCrypt from Windows, so there are no extra libraries.

**Battery history:** saved to `%APPDATA%\BudsControl\battery.csv` (one line per change) and shown as a 24 h / 7 d chart.

The link is event-driven. A reader thread blocks on the socket, and a worker thread sleeps until there's a command or a keepalive is due (after 30 s of silence). While the buds are disconnected, it checks for them every 3 s.

The window is exposed to Windows UI Automation, so screen readers work.

The protocol reference is `../PROTOCOL.md`.
