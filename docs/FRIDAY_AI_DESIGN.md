# Friday AI: design

> Status: **design v1 (5 Dec 2026)**. Private while we build it.
> Goal: a personal assistant on the level of JARVIS / FRIDAY. You say or type what you want, once. Friday decides which AI should do it, writes the right prompt, runs it, watches it, asks you before anything big, and tells you when it is done.

Friday is **not** trying to be a giant LLM. Big models already exist (Claude, Qwen, Gemini, the models in OpenCode). Friday's job is to be the **conductor**:

1. **Understand you**: English fully, basic Hindi and Hinglish, by text or voice.
2. **Know every AI on your machines**: what is installed, what it is good at, how much limit is left.
3. **Pick and prompt**: choose the best agent for the task and turn a one-line request into a complete, professional prompt.
4. **Run and watch**: a task queue, several agents at once, and progress and results.
5. **Guard**: every byte going in or out passes Friday's gatekeeper. Keys are never exposed. Big decisions always come to you.

Later Friday gets **its own model** (start with Qwen 2.5 7B, then fine-tune, then train our own small model). Over time it does more of the thinking itself.

---

## 1. The big picture

```
                ┌───────────────────────── your devices (Tailscale private network) ─────────────────────────┐
 You ──voice──▶ │  Mac app (Swift)        iPad / phones (later)        Linux laptop (Arch): deploy server     │
     ──text───▶ │  orb · mini bar ·       notifications ·              + extra compute · ntfy notifications   │
                │  dashboard              approve / reject                                                    │
                └───────┬─────────────────────────────▲──────────────────────────────────────────────────────┘
                        │ local XPC / socket          │ push notification ("done", "needs your OK")
                ┌───────▼─────────────────────────────┴───────┐
                │              FRIDAY CORE  (Rust, `fridayd`)  │
                │                                              │
                │  Understand ─▶ Plan ─▶ Route ─▶ Prompt Forge │
                │       ▲                  │           │       │
                │  Friday AI model    Agent registry   │       │
                │  (Ollama: Qwen 7B)  + limits         ▼       │
                │                               Task queue     │
                │  Memory (projects,            (SQLite, N     │
                │  you, imported from           agents at once)│
                │  other AIs)                         │        │
                │  Gatekeeper: secrets vault · network allowlist · audit log · approval gates          │
                └──────────────┬───────────────┬──────────────┬─────────────┬──────────────────────────┘
                               ▼               ▼              ▼             ▼
                         Claude Code       OpenCode        Qwen Code     Ollama (local, free)
                         (claude -p)      (opencode run)   (qwen -p)     Gemini CLI · Codex · Qoder
                                                                         Antigravity (app, you paste)
```

### Why split the Mac app and Core?
The Mac app is sandboxed with **no network**. It stays that way. It is the face of Friday (orb, voice, dashboard). Running agents needs things the sandbox forbids: starting other programs, reading project folders, and talking to the internet. So that work moves into **Friday Core**, a separate background process. It is the **only** part allowed to touch the network, and only through the gatekeeper. The app talks to Core over a local channel (an XPC service, the same pattern Friday Online already uses).

---

## 2. Languages (chosen to last)

| Part | Language | Why |
|---|---|---|
| Friday Core (`core/`) | **Rust** | Memory-safe (the modern replacement for C), one small binary that runs on macOS, Linux (Arch) and Windows, fast, great for a long-running daemon and a security gatekeeper. |
| Mac app (`Mac/`) | **Swift / SwiftUI** | Native orb, hot keys, voice, notifications. Already built. |
| Android (`Android/`) | **Kotlin / Compose** | Later. Talks to Core over Tailscale. |
| Friday AI (`ai/`) | **Python** for training only; prompts and playbooks in **Markdown/YAML** | The whole ML ecosystem (MLX, PyTorch, datasets) is Python. Never shipped inside the app. |
| Web dashboard (later, optional) | **TypeScript** | For the iPad and Windows, served by Core over Tailscale only. |

No C. When a C library is unavoidable (e.g. whisper.cpp), we use it through a maintained Rust or Swift wrapper.

---

## 3. Agent registry: knowing every AI

Core keeps a live list of every AI it can use. **Detection runs locally, with no internet and no terminal for you to open.** It checks `PATH`, the usual install folders, and `/Applications`.

| Agent | How Friday runs it (headless) | Good at | Limit source | Cost |
|---|---|---|---|---|
| **Claude Code** | `claude -p "<prompt>" --output-format stream-json` | Big coding tasks, refactors, planning, long context | 5 h / weekly % (already read by the Mac app) | Your plan |
| **OpenCode** | `opencode run "<prompt>"` (+ `opencode models` lists every model it offers) | Any model you have configured there, including free ones | Its local DB (already read) | Depends on model |
| **Qwen Code** | `qwen -p "<prompt>"` | Coding, a generous free tier | Local session files | Free tier |
| **Gemini CLI** | `gemini -p "<prompt>"` | Large context, research | Local | Free tier |
| **Codex CLI** | `codex exec "<prompt>"` | Coding | Local | Your plan |
| **Qoder** | `qodercli -p "<prompt>"` when installed; otherwise the app | Coding | Local project files (already read) | Your plan |
| **Ollama** | HTTP on `127.0.0.1:11434`, or `ollama run <model>` | Friday's own brain, private tasks, unlimited, offline | None: local | Free |
| **Antigravity** | No CLI found → `fridayd antigravity`: brief on the clipboard, app opened on the project, you paste (no keystrokes, no Accessibility) | Agentic IDE tasks | Its local files (already read) | Your plan |

Each agent is described by a small **card** (`core/agents/*.toml` later): name, binary, how to send a prompt, how to read streamed output, strengths, context size, whether it can edit files, and where its limits come from. Adding a new AI means adding one card.

### Routing: which AI gets the task
Friday picks automatically; you can always override in the interface.

1. **Classify the task** (Friday AI): coding / website / research / quick question / system action / private.
2. **Filter**: installed and signed in; not blocked by you; allowed to see this data (private → local Ollama only).
3. **Score** each candidate: `fit for task type` + `quality` − `limit pressure` − `cost` − `current load`.
   - **Limit pressure**: if a plan is above ~80% of its 5-hour or weekly limit, or the task is huge, Friday moves to free or local models (Qwen, Ollama, free OpenCode models). Your Claude limit is protected by default.
4. **Explain the choice in one line**, e.g. "Using Claude Code (best for multi-file builds; 34% of 5 h limit used)."
5. **Fallback chain**: if the agent fails or hits its limit mid-task, Friday hands the task to the next candidate and keeps the work done so far.

---

## 4. Prompt Forge: from one line to a full brief

You type: **"build me a website for a coffee shop"**. Friday must not just pass that on. The Prompt Forge expands it with a **playbook**, a checklist written by us that improves over time (`ai/playbooks/`).

Website playbook (example of what gets added):
- **Clarify, once, in one message** (only what matters): shop name, pages, colours or logo, where to deploy. Everything else gets a sensible default that Friday tells you about.
- **Spec**: pages (home, menu, about, contact/location map, order/booking), mobile-first, accessibility (WCAG AA), SEO (meta, OpenGraph, sitemap), performance budget (Lighthouse ≥ 90), real copy instead of lorem ipsum.
- **Stack default**: Next.js + Tailwind, unless the request or project memory says otherwise.
- **Quality gates**: it builds without errors, tests pass, links are checked, and screenshots are taken at phone and desktop sizes.
- **Deploy section**: a local preview first. Then deploy only on your command, to the **Arch laptop over Tailscale** or to Vercel or Cloudflare with **your** token from the vault.
- **Report format**: what was built, where it runs, what still needs you.

Each playbook is plain Markdown with a YAML header, so you can read and edit it. The knowledge from your coding-learning `.md` file becomes the first set of playbooks and Friday's "senior engineer" knowledge (`ai/knowledge/`).

---

## 5. Task queue and multiple agents

- Every request becomes a **task** with a state: `queued → planning → waiting for you → running → checking → done / failed`.
- Stored in **SQLite** inside Core, so it survives restarts.
- **Several agents in parallel** (default limit: 3). Each task gets its own working folder or git worktree, so agents never overwrite each other.
- **One-at-a-time mode** for voice ("do this, then this"): Friday runs commands in order and confirms each one.
- Live progress is streamed to the orb and dashboard. A notification is sent when the task finishes or needs you.

---

## 6. Gatekeeper: the sandbox around everything

Friday is no longer "no internet". Instead **every** connection goes through one gate that Friday controls and you can see.

- **Network allowlist per agent**: e.g. Claude Code → Anthropic's API only. Anything new is **blocked and asked about** ("OpenCode wants to reach api.example.com. Allow once / always / never?").
- **Learning mode** (first weeks): Friday logs every request and proposes rules. You (and Claude, reviewing the logs during daily tasks) approve them. Over time, Friday learns what is normal and only asks about the unusual.
- **Secrets vault**: API keys live only in the macOS Keychain (Linux: Secret Service). They are **never** put inside prompts, logs or git. Core injects them only into the one process that needs them. Outputs are scanned and any key that appears is redacted.
- **You currently have no API keys**. Everything starts with the agents you are already signed in to, plus local Ollama. When a key is needed (Vercel, Cloudflare…), Friday asks you and stores it in the vault.
- **Approval gates (always ask you)**: deploys, anything that costs money, deleting files outside a task folder, adding a new network host, using a key for the first time, `git push` to `main`, and installing software.
- **Audit log**: one readable file of every action and connection, kept for 30 days.

---

## 7. Friday AI: its own model

| Phase | When | What |
|---|---|---|
| **A. Borrow** | Now | **Qwen 2.5 7B Instruct** (≈ 4.7 GB, 4-bit) in Ollama on the 16 GB MacBook. Jobs: understand the request (EN/HI/Hinglish), classify, extract details, draft the prompt from a playbook, write the 1–2 line replies. Apple's on-device model stays the offline fallback inside the Mac app. |
| **B. Measure** | Dec | Evaluation sets in `ai/eval/`: 200 bilingual phrases → expected intent and agent. Score each model. Target ≥ 90%. |
| **C. Fine-tune** | After 19 Dec (your Mac's storage) | LoRA fine-tune of Qwen 7B with **MLX** on your Mac, using your own phrases and Friday's (opt-in) logs. The result is "Friday-7B v0". |
| **D. Own model** | 2027 | Distil into a small Friday model (1–3 B) that runs fast on any device, even the phone. |

Friday's model **does not try to be Claude**. It understands and decides, and it delegates the heavy work. Its reasoning always ends in an action ("ask Claude Code to…", "ask you to approve…").

---

## 8. Memory

- **You**: preferences and facts (the existing opt-in `memory.txt` grows into this).
- **Projects**: one memory file per project (stack, deploy target, decisions, what was done).  Opt-in: `fridayd memory add|import` creates it; nothing is saved otherwise.
- **Imported**: Friday reads other AIs' memory files (`CLAUDE.md`, `AGENTS.md`, `.opencode/`, `QWEN.md`, `GEMINI.md`) so that all agents share what they know about a project, and writes back a short summary after each task.
- All memory is plain text you can read and delete.

---

## 9. Voice (a spoken conversation)

- **Double-tap Right Option** → a **small orb appears in the centre** (the main dashboard does *not* open) → Friday says "Go ahead." and listens → you talk and pause → Friday runs it, answers aloud, and listens again → **press Right Option once** (or say "goodbye", or click the orb) to end. It closes by itself after two minutes of silence. Ending drops a sentence you had not finished.
- Friday never listens while it speaks, so it cannot hear itself. The cost: you cannot interrupt it by voice, only with the key.
- **No Accessibility permission.** Watching a lone modifier key with events needs Accessibility, which would let Friday see all typing. Instead it reads the state of that one key 25 times a second, plus a count of key presses to rule out typing with Option. You can switch it off in Settings.
- Speech-to-text on the device: Apple's **`SpeechAnalyzer` / `SpeechTranscriber`**, English or Hindi, chosen in Settings. WhisperKit was the first plan, but it must download its models and the app has no network; `SpeechTranscribing` keeps the door open for it.
- Replies: a calm, neutral voice (Apple voices first, a local neural voice like Piper later). Friday speaks only when you used your voice.
- Tracked by the existing issues for Voice-1/2/3, updated to this flow.

---

## 10. Devices and notifications

| Device | Role |
|---|---|
| **MacBook (16 GB)** | Main: Mac app, Core, Ollama (Qwen 7B). |
| **Linux laptop: Arch** | Local deploy server (Docker + Caddy), extra Core node for long jobs. Windows on the same laptop: client only. DOS: not used. |
| **Android phone, iPad 10th gen, other phone** | Notifications and approve/reject. Later: the Android app and a web dashboard. |

- All devices join one **Tailscale** network. Nothing is exposed to the public internet.
- **Phone notifications**: a self-hosted **ntfy** server on the Arch laptop (inside Tailscale) and the ntfy app on your phones. Free, private, no account. Every notification is one line: "Coffee-shop site built. Preview ready. Deploy? ✅ / ❌".
- If the Mac is closed and a task needs it, Friday sends "Open your Mac to continue <task>".
- **Study mode**: mutes everything except tasks that need your approval and failures.

---

## 11. More features to add later
1. **Daily briefing** (8 am): calendar, unread counts, what agents finished overnight, limits left.
2. **Usage-aware autopilot**: plan big jobs for when your Claude limit resets.
3. **Watch folders**: drop a file into a folder and Friday acts (e.g. a DMG → install it, a PDF → summary).
4. **Code review on push**: Friday asks a free model to review every commit before you push.
5. **Cross-AI second opinion**: for important answers, ask two models and show where they disagree.
6. **Screen-aware help**: "what's this error?" reads the frontmost window (with permission, on the device).
7. **Habits**: notices repeated commands and offers to turn them into one shortcut.
8. **Spending guard**: a monthly budget for any paid API. Friday stops at the limit and asks you.
9. **Exam/study planner** (fits your December): timetable, revision reminders, focus timer tied to study mode.
10. **Device actions over Tailscale**: "start the Arch server", "what's using my Mac", "lock my iPad".

---

## 12. Build order
Summary only. The detailed, day-by-day list with every task is in [TASKS.md](TASKS.md).

1. **Repo split** into `Mac/`, `core/`, `ai/`, `Android/` ✅ (5 Dec)
2. **Core skeleton + agent detection** ✅ (5 Dec)
3. Model discovery (Ollama, OpenCode models), limits into Core
4. Task queue (SQLite) and running one agent headless (Claude Code, then OpenCode, Qwen, Ollama)
5. Router v1 and limit-aware fallback
6. Prompt Forge + website playbook
7. Gatekeeper: vault, allowlist, approval gates, audit log
8. Notifications (ntfy) + study mode
9. Friday AI phase A (Qwen 7B intent + bilingual eval set)
10. Mac app ↔ Core link, mini orb, voice
11. Fine-tuning (after 19 Dec, on your Mac) → Android → web dashboard
