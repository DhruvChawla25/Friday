# Friday Gatekeeper: network design

Status: **decided** (see the end); not built yet. Task T26.
Related: [FRIDAY_AI_DESIGN.md](FRIDAY_AI_DESIGN.md) (privacy and approval gates), `core/src/approvals.rs` (T24), `core/src/audit.rs` (T25).

## Goal
Every network request an agent makes goes through Friday, so Friday can:
1. **allow** hosts the agent needs (its own API, package registries),
2. **ask you** the first time an agent reaches a new host (approval gate `new_host`),
3. **block** everything else,
4. **log** every connection in the audit log (host, port, agent, allowed or blocked; never the content).

## How it works

```
agent process ──(only allowed route)──▶ Friday proxy on 127.0.0.1:<port> ──▶ internet
       │                                        │
       └── sandbox: no other network ◀──────────┘ allowlist per agent, learning mode, audit
```

### 1. A local proxy inside Friday Core
- An HTTP CONNECT proxy on `127.0.0.1` (random port, chosen at start-up). For HTTPS it sees only the **host name and port** (from `CONNECT host:443`), not the content. Friday does **not** decrypt traffic: no man-in-the-middle certificate.
- Each agent run gets its own proxy credentials (`http://task-42:<random>@127.0.0.1:<port>`), so the proxy knows which task and agent a connection belongs to.
- Agents get `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY=` (empty) in their environment. Node-based CLIs also get `NODE_USE_ENV_PROXY=1`, so built-in `fetch` respects the proxy.

### 2. Per-agent allowlists
Stored in `~/Library/Application Support/Friday/gatekeeper.toml`. Example starting lists:

| Agent | Allowed from day one |
|---|---|
| Claude Code | `api.anthropic.com`, `statsig.anthropic.com`, `claude.ai` |
| OpenCode | its configured model providers only |
| Qwen Code | `chat.qwen.ai`, `dashscope.aliyuncs.com` |
| Gemini CLI | `generativelanguage.googleapis.com`, `oauth2.googleapis.com` |
| Ollama | none (local only: `127.0.0.1:11434`) |
| Every agent | package registries **while installing project dependencies**: `registry.npmjs.org`, `pypi.org`, `files.pythonhosted.org`, `crates.io`, `static.crates.io`, `github.com`, `codeload.github.com` |

These host names must be checked against each tool's docs on your Mac before they are switched on (the same rule as T05).

### 3. Learning mode (first weeks)
- New hosts are **allowed and logged** rather than blocked, unless the task is marked private.
- The daily summary lists new hosts per agent: "Claude Code reached `api.github.com` 14 times". You (or Claude, during the daily task run) approve them into the allowlist.
- After learning mode, unknown hosts trigger the `new_host` approval gate: the task waits in `waiting_for_you`.
- **Private tasks never use learning mode**: only local models, no network at all.

### 4. Making the proxy the only way out (enforcement)
A proxy alone is **cooperative**: a program can ignore `HTTPS_PROXY`. So each agent process is started inside a sandbox that allows network traffic **only to the Friday proxy port**:

- **macOS:** `sandbox-exec` with a generated profile:
  ```scheme
  (version 1)
  (allow default)
  (deny network-outbound)
  (allow network-outbound (remote ip "localhost:<proxy-port>"))
  (allow network-outbound (remote unix-socket))
  ```
  The profile also denies reading Friday's own data folder (`(deny file-read* (subpath "~/Library/Application Support/Friday"))`), so an agent cannot read the local API token (`api-token`) and approve its own gates.
  Programs that ignore the proxy then simply fail to connect: they fail closed, which is what we want. `sandbox-exec` is marked deprecated by Apple but still works on current macOS and is what several developer tools use. Friday must detect if it stops working and refuse to run unsandboxed agents (no silent downgrade).
- **Linux (Arch laptop):** run the agent in its own network namespace (`bwrap --unshare-net` plus a socket bridge to the proxy), or with `systemd-run --property=IPAddressDeny=any --property=IPAddressAllow=127.0.0.1`.

### 5. Audit
Every CONNECT is logged with `audit.rs`: time, task, agent, host, port, allowed/blocked/asked. Secrets never appear (the proxy never sees content, and the log is redacted anyway).

## What can and cannot be enforced on macOS

| | Enforced? | Notes |
|---|---|---|
| Agents started by Friday | **Yes** | `sandbox-exec` profile + proxy |
| Child processes of those agents | **Yes** | The sandbox is inherited by children |
| Which host a connection goes to | **Yes** | From the CONNECT request (host name), checked against the allowlist |
| What is sent to an allowed host | **No** | HTTPS stays encrypted end to end; Friday only sees host and size. Prompt rules and redaction (T23) are the protection here |
| Apps you open yourself (Claude app, Antigravity, browsers) | **No** | Outside Friday's control. Only a Network Extension content filter could see these |
| DNS lookups | Partly | The proxy resolves names itself, so sandboxed agents never need DNS |
| An agent that escapes the sandbox (a kernel bug) | No | Out of scope |

A full **Network Extension** (`NEFilterDataProvider`) could filter every app on the Mac by process. It needs a special entitlement, a system extension you approve in System Settings, and Developer ID signing (issue #37). It is a possible later step, not needed for v1.

## Order of work
1. Proxy with allowlist + audit (Core, testable on Linux).
2. Learning mode + `new_host` approval wired to `approvals.rs`.
3. `sandbox-exec` profile on macOS (needs your Mac to test, after 19 Dec).
4. Linux namespace on the Arch laptop.

## Decisions (made 13 Dec 2026: the recommended options)
1. **Enforcement level for v1:** proxy **+ `sandbox-exec`** (macOS) / network namespace (Linux). Agents cannot bypass the proxy; programs that ignore it fail closed.
2. **Learning mode length:** **2 weeks** from the day the gatekeeper is first switched on. After that, unknown hosts trigger the `new_host` approval gate.
3. **Package registries:** **allowed automatically while installing project dependencies** (npm, PyPI, crates.io, GitHub downloads). Global installs still go through the `install` approval gate.
4. **Network Extension:** **not now.** Friday only guards the agents it starts. Revisit after the Developer ID signing work (#37) if you want Friday to watch apps you open yourself.
