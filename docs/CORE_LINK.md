# Mac app ↔ Friday Core: how they talk

Status: **design** (task T33). Nothing here ships in the Mac app yet.
Related: [FRIDAY_AI_DESIGN.md](FRIDAY_AI_DESIGN.md), [GATEKEEPER.md](GATEKEEPER.md), [PRIVACY.md](PRIVACY.md).

## The problem
- The **Friday app** runs in the macOS App Sandbox with **no network entitlement**. That is its main privacy promise, and CI checks it (`Mac/Scripts/check-no-network.sh`).
- **Friday Core** (`fridayd`) has to start other programs (Claude Code, OpenCode, Ollama, …), use git, read their limit files, and keep the task database. None of that is possible inside the app's sandbox.

So Core runs as a **separate helper outside the sandbox**, and the app talks to it over **XPC**: local, kernel-mediated IPC with no network involved.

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
