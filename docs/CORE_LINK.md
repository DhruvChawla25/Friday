# Mac app ↔ Friday Core: how they talk

Status: **built** (task T38), except where "As built" below says otherwise.
Related: [FRIDAY_AI_DESIGN.md](FRIDAY_AI_DESIGN.md), [GATEKEEPER.md](GATEKEEPER.md), [PRIVACY.md](PRIVACY.md).

## The problem
- The **Friday app** runs in the macOS App Sandbox with **no network entitlement**. That is its main privacy promise, and CI checks it (`Mac/Scripts/check-no-network.sh`).
- **Friday Core** (`fridayd`) has to start other programs (Claude Code, OpenCode, Ollama, …), use git, read their limit files, and keep the task database. None of that is possible inside the app's sandbox.

So Core runs as a **separate helper outside the sandbox**, and the app talks to it over **XPC**: local, kernel-mediated IPC with no network involved.

## As built (T38): where it differs from the design

| Design | What was built, and why |
|---|---|
| The app registers Core with `SMAppService` and ships it in the bundle | **Not possible as designed.** Since macOS 14.2, helpers that a *sandboxed* app registers must be sandboxed too (reported on Apple's developer forums; not tried here), and Core cannot be. Instead you run `Mac/Scripts/core-agent.sh on`, which builds and signs `fridayd`, puts it in `~/Library/Application Support/Friday/bin/` and registers a LaunchAgent for your user. `off` undoes it. |
| `NSXPCConnection` in the app | The plain `libxpc` C API on both sides. `NSXPCConnection` uses a private Foundation message format that a Rust program cannot speak. |
| Both sides signed by "your Team ID" | The same Team ID when there is one. Until there is a Developer ID (#37): the **exact same certificate** ("Friday Local Signing"). Ad-hoc and unsigned builds refuse to link, on both sides, because anyone could make one with the same name. |
| `subscribe` stream | Not built. The dashboard asks again every 5 seconds while it is open. |
| "Friday Core is off" with a button for Login Items | The dashboard says "Core is not running". There is no button, because the app cannot register Core. |
| Agents are denied the Mach lookup | Waits for the gatekeeper sandbox. Until then the signature check is what stops an agent from using this link. |

Code: `core/src/link.rs`, `core/src/link_shim.c`, `Mac/Friday/Connections/Core/`, `Mac/Friday/Dashboard/CoreSection.swift`.

## Design

```
Friday.app (sandboxed, no network)
  │  NSXPCConnection(machServiceName: "com.dhruvchawla.friday.core")
  │  – the app may look up exactly this one name (mach-lookup exception)
  ▼
fridayd (LaunchAgent, not sandboxed, runs as you)
  │  checks the caller's code signature before answering
  ├── task store, router, runner, vault, approvals, audit
  └── agents ──▶ Friday gatekeeper proxy ──▶ internet (see GATEKEEPER.md)
```

### 1. Installing and starting Core
- `fridayd` ships **inside the app bundle**: `Friday.app/Contents/MacOS/fridayd`, signed with the same Developer ID (issue #37).
- A LaunchAgent plist in `Friday.app/Contents/Library/LaunchAgents/com.dhruvchawla.friday.core.plist` declares the Mach service `com.dhruvchawla.friday.core` and `BundleProgram: Contents/MacOS/fridayd`.
- The app registers it with **`SMAppService.agent(plistName:)`** (macOS 13+). macOS shows it under *System Settings → General → Login Items*, where you can turn it off at any time. There is no installer, no admin password and nothing in `/Library`.
- launchd starts `fridayd` on demand when the app connects, and keeps it running while tasks are active.

### 2. The app's one new entitlement
`com.apple.security.temporary-exception.mach-lookup.global-name` gains **one more name**: `com.dhruvchawla.friday.core` (next to the existing `com.dhruvchawla.friday.online`). It allows only a lookup of that one local service. It is **not** a network entitlement, and the no-network CI check stays as it is.

### 3. Trust in both directions
- **Core checks the app:** every incoming connection must be signed by your Team ID with the bundle ID `com.dhruvchawla.friday` (`NSXPCConnection.setCodeSigningRequirement`, or `SecCodeCheckValidity` on the audit token). Anything else is rejected before a single message is read.
- **The app checks Core:** the app accepts replies only from a process signed as `com.dhruvchawla.friday.core` by the same Team ID.
- Agents started by Core run in the gatekeeper sandbox, which denies them the Mach lookup and Friday's data folder. **An agent cannot connect to Core and approve its own request.**

### 4. Messages
One XPC method that carries small JSON messages, mirroring the local API (T32), so there is one set of operations to test:

| Request | Reply |
|---|---|
| `status` | every AI: installed, headless, limit, cost |
| `tasks.list`, `tasks.get(id)` | tasks |
| `tasks.add(request)` | the new task |
| `tasks.cancel(id)` | the task |
| `approvals.list`, `approve(id)`, `reject(id)` | what waits for you, and the result |
| `subscribe` | a stream of task updates (state changes, live output lines, already redacted) |

The XPC side calls the same Rust functions as `api.rs`; the transport is the only difference.

### 5. Why not the local HTTP API?
Talking to `127.0.0.1` from the app would need the **network client entitlement**, which would break the app's main promise. The HTTP API (T32) is for Core's other clients: the command line now, and later the phone and the web dashboard over Tailscale. The Mac app uses only XPC.

### 6. Failure handling
- If Core is not running or is turned off in Login Items, the app shows "Friday Core is off" with a button that opens Login Items. Everything that works today keeps working without Core.
- If the signature check fails (for example, a modified binary), the app refuses to talk to it and says so.

## Order of work (after 19 Dec, needs your Mac)
1. Bundle `fridayd` and the LaunchAgent plist; register with `SMAppService`.
2. XPC listener in Core (a small Swift shim or the `xpc` C API from Rust), with the code-signature check.
3. App side: `CoreConnector.swift`, built like `FridayOnlineConnector.swift`.
4. Show the task queue, agents and limits from Core in the dashboard (T38).

## Asking the brain

When none of Friday's own skills know a command, the app sends `{"op": "ask", "request": "..."}`. Core asks the local model (Ollama on this Mac) and returns what it thinks you meant. **The model only picks; the app acts:**

- An action becomes one of the commands the app already has ("open Spotify"), and runs through that skill and its rules.
- Something Friday understands but cannot do yet gets a plain "I cannot do that yet".
- Work for an AI agent goes into Core's queue. It does not start by itself.
- Erasing memory is never done on a guess: you have to say "wipe memory".

If Core or the model is off, Friday answers exactly as before.
