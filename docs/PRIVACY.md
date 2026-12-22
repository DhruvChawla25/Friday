# Privacy

The Friday app is designed so it cannot leak your data. Friday Core, the optional second part, can send your requests to AI tools; [that section](#friday-core-and-ai-agents-optional-off-until-you-turn-it-on) says exactly when.

Which feature needs which permission, and why the app stays sandboxed: [decision 0001](decisions/0001-sandbox.md).

## Guarantees

1. **No network access (the Friday app).** Friday runs in the macOS App Sandbox *without* the `com.apple.security.network.client` or `network.server` entitlements, so macOS refuses any connection Friday tries to make. `Mac/Scripts/check-no-network.sh` runs in CI and fails the build if networking APIs or entitlements appear.
2. **No accounts.** There is no sign-up, login, analytics or telemetry.
3. **Memory is opt-in and yours.** Memory is off until you enable it in Settings. Once enabled, everything Friday remembers is in one plain-text file:
   `~/Library/Containers/com.dhruvchawla.friday/Data/Library/Application Support/Friday/memory.txt`
   You can open it with **Settings → Show in Finder**, edit it in any text editor, export it, or wipe it.
4. **Other apps do their own networking.** When Friday opens Chrome or WhatsApp, those apps connect to the internet as they normally would. Friday itself only opens them.

## Unread counts (v0.2)

- **WhatsApp (the Mac app), read-only from its own data:** Friday opens WhatsApp for Mac's database on this Mac (`~/Library/Group Containers/group.net.whatsapp.WhatsApp.shared/ChatStorage.sqlite`) **read-only** and asks it for one thing: the unread chats, with each chat's name (only if "show names" is on), unread number, mute state and last-message time. Message text is never queried. Friday cannot send, post, mark as read or change anything; it has no internet access and uses no AI. The sandbox allows exactly this one file (plus its `-wal`/`-shm` journal) and nothing else in WhatsApp's folder. Readings stay in memory and are never saved or logged. No Screen Recording or Accessibility permission is needed.
- **WhatsApp Web fallback (Automation permission for Chrome):** only if WhatsApp for Mac is not installed, Friday asks Chrome for its tab titles and keeps just the number in a WhatsApp tab's title, such as `(3) WhatsApp`. Every other title is discarded at once. Friday never reads page contents, and it never opens Chrome unless you say "open whatsapp".
- **When it checks:** every 5 seconds while Friday runs (a small local query), and when you ask ("check whatsapp"). It never brings WhatsApp forward unless you say "open whatsapp".
- **Now playing (Spotify, and YouTube in Chrome and Brave, Automation permission):** Friday asks Spotify for its play state, track name and artist, and asks Chrome and Brave for the tabs whose address is a YouTube or YouTube Music video. Every other tab is skipped **inside** the AppleScript, so its title and address never reach Friday. If you turn on the browser's *View → Developer → Allow JavaScript from Apple Events*, Friday runs fixed, built-in snippets in those media tabs that return only "paused or playing" and the Media Session title and artist, never page text; the play, pause, next and previous buttons use the same fixed snippets. Note that this setting lets any app you have allowed to control that browser run JavaScript in its pages. Titles stay in memory, are shown only in the dashboard, and are never saved, logged or added to memory. Friday does not launch Spotify or a browser to check this, and asks for permission only when you click **Connect**. It checks every 3 seconds while the dashboard is open, and also when Spotify reports a change, when an app opens or quits, and when you ask.
- **Now playing in any other app (no permission):** Friday also reads macOS's own Now Playing, the same title, artist, album and position that Control Center shows, whichever app is playing. macOS answers only Apple's own programs, so Friday runs `/usr/bin/perl` with a small helper from its own bundle (`Mac/FridayNowPlaying/`). The helper can read that one item and send play/pause, next or previous, and nothing else. The same rule applies: in memory only, never saved or logged.
- **Calendar and Reminders:** Friday reads today's events for the dashboard, and other events or reminders when you ask. It adds an event or a reminder, or marks a reminder done, only when you ask. It never edits or deletes events. macOS asks for access to Reminders the first time you use them.
- **Timers:** running timers, with their names, are saved in Friday's settings until they end, so a restart does not lose them.
- **DMG list:** "what can I install" lists the names, sizes and dates of `.dmg` files in your Downloads folder. The entitlement `com.apple.security.files.downloads.read-only` allows reading that folder. The app itself opens none of the files. "install <app>" is done by [Friday Core](#friday-core-and-ai-agents-optional-off-until-you-turn-it-on), after you approve it.
- **Open apps:** "what's running" and "what's using my mac" read app names, memory and processor time from macOS, never arguments or contents.
- **First start:** on a new Mac, Friday checks WhatsApp and the calendar only after you close the welcome or open the dashboard.
- **Orb placement** uses only window **positions and sizes** from macOS. It never captures window contents.

## AI usage (v0.3)

Friday shows how much of each AI tool's limit you have used. It never contacts those services; it only reads files the tools already write on this Mac, and only the usage numbers in them.

To read those files from inside the sandbox, Friday has one extra entitlement, `com.apple.security.temporary-exception.files.home-relative-path.read-only`. It is **read-only** and limited to these paths in your home folder:

| Path | Why | What Friday reads |
|---|---|---|
| `~/.claude/projects/` | Claude Code transcripts | Only each reply's time, ID and token counts. Message text is skipped by the decoder and never kept. |
| `~/.claude/sessions/` | Open Claude Code sessions | Only `pid` and `status` (working / idle) from the `*.json` files. The folder also has `*.key` files; Friday never opens them. |
| `~/.claude/friday/` | Claude plan limits from `Mac/Scripts/friday-statusline.sh` | 5-hour and weekly used % and reset time. |
| `~/Library/Application Support/Wispr Flow/config.json` | Wispr Flow usage | Only word counts, plan name, weekly-limit date and Notetaker quota. Name, email and dictionary are not decoded. |

Friday does **not** get access to credentials: not `~/.claude/.credentials.json` or the Keychain.

"Live" comes from the list of running apps (`NSWorkspace`) and running process IDs (`sysctl`, the same call Activity Monitor uses). Friday reads no process arguments, memory or environment.

The optional `Mac/Scripts/friday-statusline.sh` runs inside Claude Code, not Friday. It writes only `captured_at` and the `rate_limits` numbers; no prompts, paths or session IDs. Nothing is installed for you: you add it to `~/.claude/settings.json` yourself.

### Friday Online (optional, separate app)

Live Claude limits can also come from **Friday Online**, a separate app with its own repository, signature and permissions. **Friday itself still has no network access.** Friday Online is the only networked component, and it answers only one question: "what are the usage limits for tool X?" It replies with percentages, reset times and a status, nothing else.

To reach it, Friday has a second entitlement, `com.apple.security.temporary-exception.mach-lookup.global-name`, with the name `com.dhruvchawla.friday.online`. It lets Friday look up that one local XPC service, which is kernel IPC on this Mac. It is not a network entitlement. Friday accepts replies only from a process signed as `com.dhruvchawla.friday.online`.

- Friday contains only a thin connector (`Mac/Friday/Connections/AIUsage/FridayOnlineConnector.swift`). None of Friday Online's server, network or credential code is in Friday.
- Friday asks only while the dashboard is open, at most once a minute per tool.
- Friday never sees a token. Friday Online reads Claude Code's sign-in from the Keychain itself, and macOS asks you first.
- If Friday Online isn't installed or running, Friday says "Friday Online app not running" and uses only local data.

## Screenshot and snip

When you type `screenshot` / `snip` (or press the camera / crop buttons), Friday captures the screen with Apple's ScreenCaptureKit and saves **one PNG to your Desktop**. That is the only time Friday writes an image to disk, and only because you asked.

- **Nothing is uploaded.** Friday still has no network entitlement. The image goes to `~/Desktop` and, so you can paste it, to the clipboard. (If you have turned on *Desktop & Documents* in iCloud, macOS itself syncs your Desktop; Friday does not.)
- **Friday is not in the picture.** It hides its dashboard and orb first and also excludes its own windows from the capture.
- **Permission:** macOS asks you to allow Friday under *System Settings → Privacy & Security → Screen & System Audio Recording*. Until you do, Friday replies with that path and shows an **Allow** button that opens the pane. You can turn it off there at any time.
- **Entitlement:** `com.apple.security.temporary-exception.files.home-relative-path.read-write` with exactly one path, `/Desktop/`. It lets the sandboxed app create files in `~/Desktop` and nowhere else in your home folder. Friday only ever creates new files there; it never overwrites one (a clash becomes `… (2).png`) and never reads or deletes other files.

## Talking to Friday

- **The talk key** (double-tap Right Option) needs no Accessibility or Input Monitoring permission. Friday asks macOS whether that one key, Command, Control or Shift is down, and how many keys have been pressed in total. The count is only a number, used to tell a tap from typing with Option; Friday never learns which other keys you press. Turn it off in *Settings → Voice*.
- **The microphone** is open only while the orb in the centre says *Listening*, and macOS shows its orange dot. It closes while Friday works or speaks, when you end the conversation, and after two minutes of silence. macOS asks for your permission the first time. This needs one entitlement, `com.apple.security.device.audio-input`.
- **Your voice stays on this Mac.** Speech becomes text with Apple's `SpeechTranscriber`, which works only on the device. Audio is held in memory and never saved. While the microphone is open Friday hears whatever the room hears, other people and music included, and treats it as you.
- **The text** of what you said is handled like a typed command: it appears in the dashboard, in memory only, for up to 24 hours. Nothing is added to `memory.txt` unless you ask.
- **Speech models come from Apple.** Friday cannot download anything. If a language is missing (Hindi usually is), the *Download* button in *Settings → Voice* asks **macOS** to fetch it from Apple. That is the one time a button in Friday causes a download, and none of your data is part of it.

## Friday Core and AI agents (optional, off until you turn it on)

Friday is gaining a second part, **Friday Core** (`fridayd`), that hands bigger jobs to AI tools you already use (Claude Code, OpenCode, Qwen Code, Gemini CLI, Ollama). This changes what "Friday" sends and stores, so here it is plainly. Design: [CORE_LINK.md](CORE_LINK.md) and [GATEKEEPER.md](GATEKEEPER.md).

**How the app uses it:** while the dashboard is open, Friday asks Core every 5 seconds for its tasks, what waits for you, and each AI's limit, and sends your Approve or Reject. Nothing from Core is saved by the app. Core runs only after you run `Mac/Scripts/core-agent.sh on`; until then Friday shows "Core is not running". The mach-lookup entitlement described under Friday Online has a second name for this, `com.dhruvchawla.friday.core`. Each side checks that the other is signed by the same person before it reads anything.

**What stays the same**
- The **Friday app** keeps its guarantees above: App Sandbox, no network entitlement, checked in CI. It talks to Core only over local XPC (one more Mach service name, not a network entitlement).
- No accounts, no analytics, no telemetry, in the app or in Core.

**What is new and honest to know**
- **Core is not sandboxed.** It runs as you, as a background item you can switch off with `Mac/Scripts/core-agent.sh off` or in *System Settings → General → Login Items*. It has to be outside the sandbox to start other programs and use git.
- **Your request goes to the AI you (or the router) pick.** When a task runs on Claude Code, Gemini CLI, Qwen Code or a cloud model in OpenCode, the task text and the files that agent reads are sent to that company (Anthropic, Google, Alibaba, or OpenCode's provider), under **their** privacy terms, exactly as if you had run the tool yourself. Friday adds nothing about you.
- **Project memory is opt-in, and travels with your tasks.** Friday keeps notes about a project only after you run `fridayd memory add` or `fridayd memory import` in its folder. From then on, tasks you start from that folder with `fridayd run` include those notes (at most 2,000 characters, secrets masked), so a cloud AI sees them too. `fridayd memory show` lists them and `fridayd memory wipe` deletes them.
- **Commands Friday does not know go to the local model.** With Core on, the app passes them (typed or spoken) to Core, which asks Ollama on this Mac. They are not stored, and not sent anywhere. The one exception you will see: work for an AI agent is saved as a task in Core's queue, and Friday tells you so.
- **Questions Friday cannot answer go to a Qwen model on this Mac**, through Ollama. Nothing is stored or sent anywhere. If it does not know, Friday offers to ask Claude, and does so only after your "yes".
- **Project updates:** "give me updates on the … project" reads that folder in `~/Projects`: its last commits, branch, number of uncommitted files, and the status heading of its README, STATUS, TODO or TASKS file. It is read-only, and nothing leaves your Mac.
- **Core does some things on your Mac for the app.** When the local model understands a command the sandboxed app cannot carry out (volume, dark mode, Wi-Fi, turning the screen off, battery, memory and disk, finding a file by name, opening a folder, website or settings page, sums and conversions), Core does it with fixed macOS programs. Brightness, Bluetooth and Focus run shortcuts that you make yourself, by fixed names. For your own apps, Core runs the commands you wrote in `apps.txt`. The model cannot make up commands. Nothing here sends anything, and the two actions that delete or install have their own rules, below. The audit log keeps the action's name and whether it worked, not the details. Opening a website opens your browser, and a song opens Spotify's search.
- **Emptying the Trash** cannot be undone, so Core does it only after you type or say the full sentence Friday shows you. The model cannot do it.
- **Installing an app** from a disk image in Downloads waits for your Approve in the dashboard. Core refuses apps that are unsigned or whose signature is broken, and installs only the exact file you approved. An app it replaces goes to the Trash. The first time you open the new app, macOS checks it as usual.
- **Asking Claude, Antigravity or Stitch** puts your prompt on the clipboard and opens that app or page. You paste and send it. Until you copy something else, other apps can read the clipboard. Saved secrets and known key formats are masked first, and a prompt that looks private is copied only if you add "anyway".
- **Notes** you ask Friday to keep go to `~/Friday/notes.txt`, a plain-text file you can edit or delete.
- **Private requests never become a web search, and private tasks use local models only.** Fixed rules in Core, not the model, decide what is private: health, money, identity papers, passwords, mail and messages, and anything you call private. When health or money could be meant either way, it counts as private. Those tasks go only to a local model (Ollama, LM Studio), and fail if there is none, instead of falling back to the cloud. Rules can miss things, so say "private" when you want to be sure.
- **Your own server, if you link one.** After `fridayd server connect`, `fridayd run` can send a big job, private ones included, to Friday on your own server over Tailscale and says so. The same local-model rule applies there. `fridayd server deploy` copies a project folder to that server after you approve it; `.env` files, keys, credentials and `.git` are never copied.
- **Secrets** you save with `fridayd secret set` live in the macOS Keychain. Core uses them itself, for example for your server's token. Agents do not get them: passing one to an agent as an environment variable is planned, not connected yet. Core masks the values as `[secret]` in the output it prints, results and the audit log. A task's own `task.log` is the agent's raw output and is not masked.
- **What waits for your approval today:** deploying with `fridayd server deploy`, and installing an app from a disk image. Gates for what the AI agents do (spending, deleting outside the task folder, installing software, pushing to `main`, a key's first use and a new network host) are designed but **not connected to the agents yet**. Until they are, an agent you start is limited only by its own permission settings. `fridayd budget` shows what paid runs have cost this month; it does not stop a run.
- **Network gatekeeper (planned):** agents' traffic will go through a local proxy with a per-agent allowlist, enforced by a sandbox profile, and logged. **Until it is built, agents use the network the way they normally do.**

**What Core stores on this Mac** (in `~/Library/Application Support/Friday/`)

| File | What | Kept |
|---|---|---|
| `memory/*.txt` | Project notes you added or imported, plain text you can edit | Until you wipe them |
| `core.db` | Tasks: your request, state, which AI, the redacted result, and approvals. For an install: the disk image's path, size, date and SHA-256, and the app's name, version and signer | Until you delete them |
| `~/Friday/tasks/<id>/` | Each task's work folder and `task.log` (the agent's output) | Until you delete them |
| `audit/YYYY-MM-DD.jsonl` | One line per action (who, what, when), redacted | 30 days |
| `vault-names.txt` | Names of saved secrets, **never values** | Until you delete them |
| `api-token` | Random token for the local API, readable only by you | Until you delete it |
| `server.txt` | Your server's address, if you linked one (its token is in the Keychain) | Until you delete it |
| `apps.txt`, `exams.txt`, `courses.txt` | Your own app list, exam dates and course details, if you use them | Until you delete them |
| `~/Friday/notes.txt` | Notes you asked Friday to keep | Until you delete them |
| `budget`, `reply-language` | Your monthly budget and reply language, if you set them | Until you delete them |
| `bin/fridayd`, `ai/prompts/` | Core itself and the local model's instructions | `core-agent.sh off` removes Core; the instructions stay |
| `study-mode` | Present while study mode is on, with its end time if you gave one | Until it is turned off |

**The local API and web dashboard** ([WEB_DASHBOARD.md](WEB_DASHBOARD.md)) run only while you run `fridayd serve`. They listen on this Mac only, plus its Tailscale address with `--tailnet`, and every request for data needs the token.

**The Android app** ([Android/README.md](../Android/README.md)) talks only to your own Core over Tailscale. Its token is encrypted on the phone and never backed up. Its notifications never say what an approval is for.

**Phone notifications through ntfy (planned, nothing is sent yet)** will go to your own ntfy server on your Arch laptop over Tailscale ([NTFY_SETUP.md](NTFY_SETUP.md)), never to a public service, and will be redacted first.

## Limits that stay

- **WhatsApp:** Friday reports *who* has sent unread messages. It never reads or reports message text.
- **Mail:** Friday has no mail feature on this Mac and does not read your mail.
- **The screen:** Friday captures it only for screenshots and snips you ask for (see above). It does not read other apps from the screen and does not use Accessibility.
- **Blocked:** Friday refuses to open the Instagram app, and Core refuses to open instagram.com and snapchat.com. The list is fixed in the code.
