# Plan: auto-switch per app

**Status:** planned, not started. Low priority.

## Goal

Change the buds' settings automatically based on what you're doing. Examples:

| When | Then |
|---|---|
| A call starts (Teams, Zoom, Meet, WhatsApp, phone call) | Noise cancelling, game mode off |
| A game is in the foreground | Game mode on |
| Spotify / YouTube Music is playing | Your music EQ |
| Nothing matches | Go back to what you had before |

Each "then" is a **profile**: the same saved combination Android already has (noise mode + EQ + game mode).

## How it works

### Rules
- A rule is *trigger → profile*.
  - **Triggers:** an app in the foreground, an app playing audio, or "in a call".
  - **Priority:** call > foreground app > playing app > default.
- When the winning rule changes, apply its profile. When no rule matches, restore the settings that were active before the first rule kicked in.
- **Debounce** (about 2 s), so alt-tabbing doesn't flip settings back and forth.
- **Manual override wins:** if you change a setting yourself (in the app or with the buds' buttons) while a rule is active, rules pause until the trigger changes.
- Rules live with the profiles, in the same JSON format on both platforms, so a rule set could later be shared or synced.

### Windows: event-driven, nothing polled
| Trigger | Detection |
|---|---|
| Foreground app | `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` → process name of the window. Fires only when the focus changes. |
| App playing audio | WASAPI `IAudioSessionManager2` session notifications: which process has an active audio session. |
| In a call | Microphone in use: the `CapabilityAccessManager\ConsentStore\microphone` registry entries (`LastUsedTimeStop == 0` means in use), watched with `RegNotifyChangeKeyValue`. |

Needs: `windows-sys` features for accessibility hooks and COM/audio, and a **Profiles** card on Windows (Android has one, Windows doesn't yet). This is the first step.

### Android: no special permissions where possible
| Trigger | Detection |
|---|---|
| In a call | `AudioManager.addOnModeChangedListener` (`MODE_IN_CALL` / `MODE_IN_COMMUNICATION`). Event-driven, **no permission**. |
| App playing audio | `MediaSessionManager.addOnActiveSessionsChangedListener`. Needs notification-listener access (one toggle in settings, explained in the app). |
| Foreground app | `UsageStatsManager` needs "usage access" and polling. Skip at first: calls + playing app cover most cases. |

Runs inside the existing foreground service, so it works with the app closed.

### Phone and PC together (dual connection)
Both apps could try to apply rules at once. Rule: **a device only applies a rule for activity on itself**, and only on a change. The last change wins, which matches what you'd expect: the device you're actively using sets the mood.

## Steps
1. **Windows:** a Profiles card, with the same JSON format as Android, stored in `%APPDATA%\BudsControl\profiles.json`.
2. **Shared rule engine:** pure logic, unit-tested. Inputs are triggers, the output is a profile to apply or "restore". Done twice (Rust + Kotlin), as the protocol is.
3. **Windows triggers:** foreground hook → audio sessions → microphone-in-use.
4. **Android triggers:** call mode → media sessions.
5. **UI:** a "Rules" card listing *app or "calls" → profile*, with a picker for running/installed apps, a master on/off switch, and a "paused (manual override)" indicator.
6. **Docs:** README sections, and a note in the release.

Estimate: about a day of work.

## Open questions
- Should "restore" go back to the settings before the rule, or to a chosen default profile? Proposal: the settings before the rule.
- Should Windows also react to the phone being in a call? The buds don't report that, so no, not without a phone ↔ PC link.
