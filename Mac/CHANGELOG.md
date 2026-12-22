# Changelog

All notable changes to Friday are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
- Screenshot and snip tool, saved to the Desktop.
- Dashboard usage bars for Claude, Antigravity, Qwen Code, Qoder, Wispr Flow and OpenCode (offline).
- Dashboard history and a WhatsApp unread pop-up.
- `make install`, with stable local signing so macOS permissions survive rebuilds.
- Contributor hardening: license headers, security policy, code of conduct.
- Now Playing: Spotify and YouTube / YouTube Music tabs in Chrome, with play/pause, next, previous and show.
- WhatsApp unread chats read from WhatsApp for Mac's own data on this Mac (read-only, never message text).
- Commands: "what's running", "close <app>", "what can I install" (DMGs in Downloads), and a did-you-mean suggestion.
- Launch at login toggle.
- Apple Intelligence availability in the dashboard.
- Structured logging with os.Logger.
- This changelog and a version-bump script.
- Timers: set, list and cancel several by voice or text. They survive a restart.
- Calendar and reminders: ask what is on, add an event or a reminder, and mark a reminder done.
- "install <app>" installs a disk image from Downloads after you approve it in the dashboard.
- Ask Claude, Antigravity or Stitch: Friday copies your prompt and opens the app; you paste and send.
- Briefing, tasks, AI limits, server status, your own apps and study mode from the app.
- Brightness, Bluetooth and Focus through your own shortcuts, notes, network and heat status, and emptying the Trash after your exact sentence.
- "What should I work on" ranks your tasks and remembers course details.
- A welcome on first start explains Friday, its privacy promise and each permission. Reopen it from Settings.
- A UI test for the dashboard (`make uitest`), also run in CI.
- Friday remembers its own question: after "What should I ask Claude?" your next words are the prompt.
- "give me updates on the … project" says where a project in `~/Projects` stands.
- "open a new terminal window", and "open OpenCode" or "open Claude Code" in Terminal.
- Questions Friday cannot answer go to a Qwen model on this Mac, then, if you say yes, to Claude.

### Changed
- The orb is never placed at the bottom of the screen.
- "Open app" also searches `~/Applications`.
- AI usage shows only Claude and Wispr Flow, side by side.
- Calendar no longer asks to connect again when access is already granted.
- Private requests never become a web search, and private tasks stay on local models.
- WhatsApp and Calendar are now connectors behind one protocol, so a new app is one small type.

- Say it naturally: "okay, can you open Safari for me please" works. Erasing still needs the exact sentence.
- When you speak, names that are often misheard (Claude, OpenCode, Ollama, Qwen, Realme) are put right when the sentence makes them clear.
- "open code" opens OpenCode, not Xcode. Say "open VS Code" for Visual Studio Code.
- The time and date are given only when you ask for them.

### Removed
- Screen recording for WhatsApp, and the Antigravity, Qwen Code, Qoder, OpenCode and Mail tiles.

### Fixed
- Memory reads files with CRLF line endings.
- Accessibility and privacy fixes.

## [0.2.0] - 2026-11-25

### Added
- 3D ribbon orb, dashboard, connections screen and app icon.
- WhatsApp connection through the Mac app's Dock badge.

### Removed
- Chrome connection.

## [0.1.0] - 2026-11-25

### Added
- Native macOS menu bar assistant foundation.
- Floating panel with a minimize control, shown on launch.
- Single-instance enforcement.

[Unreleased]: https://github.com/DhruvChawla25/Friday/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/DhruvChawla25/Friday/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/DhruvChawla25/Friday/releases/tag/v0.1.0
