# Planned updates

This file lists what is decided, in the order we plan to build it. ✅ means it is in the code, even if no release has it yet. Friday Core's tasks are in [TASKS.md](TASKS.md). Most items here are tracked as one or more small [GitHub issues](../../issues), grouped by milestone. Pick any issue labelled **`good first issue`** to start.

## Release labels

Every published version is named after its phase:

| Phase | Version | Milestone |
|---|---|---|
| Phase 1: Foundation | v0.1.0 ✅ | — |
| Phase 2: UI/UX | v0.2.0 ✅, fixes in v0.2.x | `Phase 2 — UI/UX` |
| Phase 3: Commands (install DMGs, prompt agents) | v0.3.0 | `Phase 3 — Commands` |
| Phase 4: AI & backend | v0.4.0 | `Phase 4 — AI & Backend` |
| Phase 5: Voice | v0.5.0 | `Phase 5 — Voice` |
| Phase 6: UI refresh | v0.6.0 | `Phase 6 — UI Refresh` |
| Release quality (Apple-level polish) | v1.0.0 | `v1.0 — Release Quality` |

## Phase 2 fixes (v0.2.x)

- ✅ **Orb never sits at the bottom** (#1). The bottom of the screen belongs to the Dock. The orb uses the top-left, top-right or another open space only.
- ✅ **Calendar stays connected** (#3). It no longer asks again after you have connected it.
- ✅ **Chrome as a fallback** (#4). If the WhatsApp Mac app is not installed, read WhatsApp Web's unread count from Chrome tab titles, as in the first v0.2 build.
- ✅ **Dashboard stays open during commands** (#46). It closes only with the minimize button, Esc, the orb or the hotkey.
- ✅ **Latest reply on top, History below** (#47). History is kept in memory only and entries are deleted after 24 h.

## Phase 3: Commands

- ✅ **"What can I install"** (#7) lists the DMGs in Downloads.
- **Install a DMG for you** (#8): copy the app into Applications, eject. Friday Core has to do this, and it asks you first.
- **Send prompts to agents** (#9, #10, #11). On the command line, `fridayd run` picks an AI such as Claude Code and runs it, and `fridayd antigravity` puts the prompt on the clipboard and opens the app for you to paste. In the app, a request for an agent only joins Core's queue. Stitch is not started.
- ✅ **Screenshot and snip**, saved to the Desktop.

Friday never types into another app: see [decision 0001](decisions/0001-sandbox.md).

## Phase 4: AI & backend (the focus now: the backend must work very well)

- ✅ **AI understands normal sentences** (#12, #15), when Friday Core and Ollama are on. If no skill knows a command, Core asks the local model, which picks one of Friday's skills. Without Core, Friday offers "did you mean".
- **More of the model's skills.** The model knows skills that Friday cannot carry out yet, such as timers, reminders, brightness and Bluetooth. Friday answers those with "I cannot do that yet".
- ✅ **Mac actions through Core**: volume, dark mode, Wi-Fi, screen off, battery and disk, find a file, open a folder, website or settings page, sums and conversions.
- ✅ **WhatsApp unread chats** come from WhatsApp's own database, read-only. This replaced the plan to read the screen (#21 to #24).
- ✅ **Rechecks by itself** (#25). Every 10 minutes, when the unread count changes, and on wake. It pauses while the Mac sleeps.
- ✅ **Running apps** (#18, #19, #20). "What's running" lists open apps, "what's using my mac" shows the heaviest, "close Spotify" asks an app to quit.
- **A Connector protocol** (#27), so new apps plug in easily.

### Decision: Swift (Apple Foundation Models) vs Python for the AI

**What was built in the end:** neither runs inside the app. The model is `friday-4b`, a fine-tuned Qwen 3.5 4B that Ollama runs on this Mac and Friday Core asks. Python is used only for [training](../ai/training/README.md). The app uses Foundation Models only to show whether Apple Intelligence is available. The original comparison is kept below.

| | **Swift + Apple Foundation Models** (recommended) | **Python** (e.g. MLX / llama.cpp / transformers) |
|---|---|---|
| Runs offline | Yes, on-device | Yes, with a downloaded model |
| Already on your Mac | **Yes**: macOS 26 ships the model; `availability: available` was checked on this Mac | No. Must bundle Python (~60–100 MB) plus a model (1–8 GB) inside the DMG |
| "Send the DMG to anyone" | Works on any Apple-Intelligence Mac with nothing to install | Huge download; the sandbox and code signing of a bundled interpreter are hard |
| Speed / battery | Optimised for Apple silicon and the Neural Engine | Good with MLX, heavier with others |
| Calling Friday's skills | Built-in **tool calling**: each Skill becomes a Tool | Must build our own bridge between Python and Swift (process + JSON) |
| Model quality | Small (~3B) model, good at intent → action | Can run bigger models: better open-ended answers |
| Learning curve | One language for the whole app | Two languages, two toolchains |

**Recommendation at the time:** Swift with Apple Foundation Models for Friday's brain. It is what Apple itself would do for an offline assistant: no extra runtime, private, fast, and a simple DMG. Python stays useful for **experiments** (trying bigger models, measuring accuracy). If we later need a bigger model, the natural next step is **MLX Swift**, which runs the same open models as Python's MLX but inside the app.

## Phase 5: Voice

- ✅ **Double-tap Right Option** (#28) starts a hands-free conversation; one tap ends it. ⌃⌥Space stays for typing.
- ✅ **On-device speech-to-text** (#29) with Apple's `SpeechTranscriber`. Friday's commands are English only for now.
- ✅ **Spoken replies** (#30) in a calm, flat voice.

## Phase 6: UI refresh

- Replace the current gold ribbon look with a more seamless orb and dashboard. Design first in Stitch.

## Release quality (v1.0)

- ✅ Launch at login (#35), changeable dashboard shortcut (#41), Shortcuts and Spotlight actions (#42), String Catalog (#43), privacy manifest (#40), changelog and version script (#39).
- ✅ Accessibility: VoiceOver labels, Reduce Motion, Reduce Transparency (#32, #33). Energy: animations pause when nobody can see them (#34).
- UI test for the dashboard (#44): written and built (`make uitest`, and its own CI job), waiting for its first run.
- First-run onboarding (#36), Developer ID signing and notarization (#37), styled DMG window (#38).

See the `v1.0 — Release Quality` milestone.
