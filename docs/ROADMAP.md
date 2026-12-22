# Roadmap

Each phase ships as its own tested GitHub release. The newest release is v0.2.0. Much of the later phases is already in the code but not released yet.

✅ released · 🔨 partly built, not released · ⬜ not started

| Phase | Release | Scope |
|---|---|---|
| **1. Foundation** ✅ | v0.1.0 | Skill system, time/date, open apps, opt-in `memory.txt`, offline sandbox, DMG, CI |
| **2. UI/UX** ✅ | v0.2.0 | Rotating 3D ribbon orb (JARVIS orange). Draggable with per-app positions; avoids toolbars and desktop icons; follows the cursor's screen; moves away or hides in full screen. Click to open the centred dashboard with **Connected** tiles: WhatsApp and Calendar (EventKit). Since v0.2.0, WhatsApp counts come from its own database on this Mac, and the Mail placeholder is gone. App icon in the Dock with an unread badge. |
| **3. Commands** 🔨 | v0.3.0 | Built: list the DMGs in Downloads, screenshot and snip, Now Playing controls. Install an app from a disk image after you approve it, and ask Claude, Antigravity or Stitch (Friday copies the prompt, you paste it). From the command line, `fridayd run` sends a prompt to the best AI. Open: trying these on screen in the signed app. |
| **4. AI & backend** 🔨 | v0.4.0 | Built: Friday Core with its own local model (`friday-4b`, in Ollama) for sentences the app does not know; Mac actions such as volume, dark mode, Wi-Fi and finding files; Core's tasks and approvals in the dashboard; WhatsApp unread chats from its database; rechecks every 10 minutes, on wake and when the count changes; list and close running apps; timers, calendar and reminders; notes, briefing, study mode and your own apps. Open: Steam, web search, mail and WhatsApp drafts, which the model knows but Friday cannot do yet; approval gates for what AI agents do. |
| **5. Voice** 🔨 | v0.5.0 | Built: double-tap Right Option for a hands-free conversation; speech recognition and spoken replies on this Mac. |
| **6. UI refresh** ⬜ | v0.6.0 | A more seamless orb and dashboard design. |
| **v1.0** 🔨 | v1.0.0 | Built: launch at login, VoiceOver labels, Reduce Motion and Reduce Transparency, pausing animations nobody can see, changeable shortcut, Shortcuts and Spotlight actions, privacy manifest. First-run welcome. A UI test for the dashboard. Open: notarization, a styled DMG window. |

Details and decisions: [PLANNED_UPDATES.md](PLANNED_UPDATES.md).

Out of scope: Instagram and Snapchat, and any network access in the Mac app. The Android app ([`Android/`](../Android)) talks to Friday Core over Tailscale. It is built but not yet tried on a phone.
