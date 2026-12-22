# 0001: Keep the app sandbox

- **Status:** decided 2026-11-25 (issue #6)
- **Related:** [PRIVACY.md](../PRIVACY.md), [CORE_LINK.md](../CORE_LINK.md)

## The question

Installing apps, sending prompts to other apps, quitting apps and reading the screen all touch things the macOS App Sandbox restricts. Three ways to get them were considered:

- **A. Keep the sandbox** and add narrow exceptions one at a time.
- **B. Remove the sandbox** and rely on `check-no-network.sh` to keep the app offline.
- **C. Add an Accessibility helper** that clicks and types in other apps.

## Decision

**A.** The Friday app stays in the App Sandbox with no network entitlement, and there is **no Accessibility helper**. Work the sandbox does not allow runs in **Friday Core** (`fridayd`), a separate program outside the sandbox that you turn on yourself.

Why:

- Without the network entitlement, macOS itself stops the app from going online. Without the sandbox, that promise would rest on our own source check alone.
- Accessibility lets a program read and control every other app. Friday's features do not justify that.
- Core is a separate process with its own signature. The app works without it, and you can switch it off.

## Rules that follow

1. A new exception in the app names exact paths, apps or services, and is described in PRIVACY.md in the same change.
2. No feature may need Accessibility or type into another app. Friday can put a prompt on the clipboard and open the app; you paste.
3. Core runs fixed programs with checked arguments for the app. It never builds a shell command from your words or the model's.
4. Anything that installs, spends or cannot be undone asks you in the app first.

## What each feature needs

Checked on 2026-12-23 against `Mac/project.yml`, `Mac/Friday/App/Friday.entitlements` and the code. "Permission" is what macOS asks you for.

### In the app (sandboxed)

| Feature | Entitlement | Permission |
|---|---|---|
| Time and date, list open apps, open an app | None beyond the sandbox | None |
| Quit an app (`NSRunningApplication.terminate`) | None | None. **Still to confirm by hand** in the signed app, because the sandbox may refuse it; Friday then says "Could not close …" |
| What is using the Mac (`proc_pidinfo`) | None | None |
| List DMGs | `files.downloads.read-only` | Downloads folder, if macOS asks |
| Memory (`memory.txt`) | None: it is in the app's own container | None |
| Export memory | `files.user-selected.read-write` | You pick the file |
| Screenshot and snip | Read-write exception for `/Desktop/` | Screen & System Audio Recording |
| Calendar and reminders: read, add, tick off a reminder | `personal-information.calendars` | Calendars, Reminders |
| Timers | None | None |
| WhatsApp unread counts | Read-only exception for `ChatStorage.sqlite` and its two journal files | Access to WhatsApp's data, if macOS asks |
| WhatsApp Web fallback | `automation.apple-events`, exception for Chrome | Automation: Chrome |
| Playing media: Spotify, Chrome, Brave | `automation.apple-events`, exceptions for those three apps | Automation, for each app |
| Playing media: any other app | None: `/usr/bin/perl` loads a helper from the app bundle | None |
| AI usage | Read-only exceptions for three `~/.claude` folders and Wispr Flow's `config.json` | None |
| Talking to Friday | `device.audio-input` | Microphone, Speech Recognition |
| Talk key, dashboard shortcut, orb placement | None | None |
| Reach Core and Friday Online | `mach-lookup` exception for those two names | None |

### In Friday Core (not sandboxed)

| Feature | How | Permission |
|---|---|---|
| Volume | `osascript`, a fixed line | None |
| Dark mode | `osascript` to System Events, a fixed line | Automation: System Events |
| Wi-Fi on or off | `networksetup` | None |
| Screen off | `pmset displaysleepnow` | None |
| Battery, memory, disk, load, heat | `pmset`, `memory_pressure`, `sysctl` | None |
| Find a file | `mdfind`, by name, in your home folder | None |
| Open a folder, website, settings page or Spotify search | `open` | Folder access, if macOS asks |
| Brightness, Bluetooth, Focus | `shortcuts run`, only shortcuts you made with fixed names | Whatever the shortcut needs |
| Notes | Core adds a line to `~/Friday/notes.txt` | None |
| Empty the Trash | Only after your exact sentence, never on the model's word | Finder or the Trash folder, if macOS asks |
| Install a DMG (#8) | `hdiutil`, `codesign` and a copy into `/Applications`, after you approve it in the app | Downloads and App Management, if macOS asks |
| Ask Claude, Antigravity or Stitch (#9, #10, #11) | Clipboard, then open the app or page; you paste and send | None |
| Briefing, tasks, AI limits, server status, study mode | Inside Core | None |
| Your own apps | The commands you wrote in `apps.txt` | Whatever they need |
| New Terminal window, or an AI tool in it | `open` with a folder or the tool's own program, never a command line | None |
| Project updates | `git`, read-only, in `~/Projects`, with the project's own programs switched off | None |
| Answer a general question | A Qwen model in Ollama on `127.0.0.1` | None |
| Sums and conversions | Inside Core | None |
| Understand free-form commands | Ollama on `127.0.0.1` | None |
| Run an AI agent (Claude Code and others) | The agent's own command line, started with `fridayd run` | Whatever that agent needs |
| Hand a prompt to Antigravity | `fridayd antigravity`: clipboard, then open the app; you paste | None |

### Not built on this branch

| Feature | Where it belongs |
|---|---|
| Read WhatsApp from the screen (#21 to #24) | Dropped. Friday reads the unread counts from WhatsApp's own database instead. |

## Consequences

- Without Core, those features are missing: the dashboard says Core is not running, and commands only Core can carry out get the usual "not recognised" reply. The rest keeps working.
- Core has your full user rights, so its checks matter more than the app's. The agents it starts are not sandboxed yet; the planned fix is in [GATEKEEPER.md](../GATEKEEPER.md).
- Temporary exceptions are not a fit for the Mac App Store. Friday ships as a DMG.
