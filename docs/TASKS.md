# Friday AI: task list

The daily plan. **Every day at 6 pm IST** Claude takes the **next 2–3 unchecked tasks**, does them on the `friday-dev` branch, ticks them here, and sends a one-line phone notification.
Small tasks on purpose: more contribution, less of your Claude limit.

Each task becomes a GitHub issue (`tools/create-issues.py` turns this file into issues once GitHub access works).
Format: `- [ ] **T##** Title · labels` → what to do → **Done when**.

Design: [FRIDAY_AI_DESIGN.md](FRIDAY_AI_DESIGN.md).

---

## Sat 5 Dec: foundations ✅
- [x] **T01** Split the repo into `Mac/`, `core/`, `ai/`, `Android/` · `area: core`, `size: S`
  → Move the app into `Mac/`, fix CI, docs and CODEOWNERS paths. **Done when** CI points at `Mac/` and the README shows the layout.
- [x] **T02** Friday Core skeleton + agent detection · `area: core`, `size: M`
  → Rust crate `core/` with `fridayd agents`; catalog of 12 AIs; detection by files on disk only. **Done when** `cargo test` passes.
- [x] **T03** Model discovery · `area: core`, `size: S`
  → `fridayd models`: `ollama list`, `opencode models`, Claude Code aliases, 5 s timeout. **Done when** tests pass.

## Sun 6 Dec
- [x] **T04** CI for Friday Core (Linux runner, cheap) · `area: core`, `area: release`, `size: S`
  → `.github/workflows/core.yml`: fmt, clippy `-D warnings`, test; runs only when `core/**` changes. **Done when** the workflow is green.
- [ ] **T05** Verify headless flags for Qoder, Cursor Agent, Copilot CLI, LM Studio · `area: core`, `size: S`
  → Check each tool's official docs; fix `headless` args; set `flags_verified`. **Done when** every catalog entry is verified or marked "app only".
  → Qoder, Copilot CLI and LM Studio are checked against their own docs. Left: Cursor Agent, whose docs now lead to another tool. Run `cursor-agent --help` on a Mac that has it; until then the router does not pick it.
- [x] **T06** Limits: Claude Code · `area: core`, `size: S`
  → `core/src/limits.rs`: read `~/.claude/friday/rate-limits.json` (written by `Mac/Scripts/friday-statusline.sh`), return 5 h % / 7 d % / reset time; "unknown" when older than 5 min. **Done when** parsing tests pass.

## Mon 7 Dec
- [x] **T07** Limits: OpenCode, Qwen Code, Gemini CLI, Ollama · `area: core`, `size: S`
  → Local files only (same sources as `Mac/Friday/Connections/AIUsage/`). Ollama = unlimited. Never guess: "unknown" is a valid answer. **Done when** tests pass.
  Note: OpenCode, Qwen Code and Gemini CLI keep no quota numbers on disk (their counters are server-side), so they read "unknown" until Friday Online feeds live numbers. Ollama and LM Studio = unlimited.
- [x] **T08** `fridayd status` · `area: core`, `size: S`
  → One table: agent · installed · headless · limit used · cost. `--json` too. **Done when** it prints on a machine with no agents and with some.

## Tue 8 Dec
- [x] **T09** Task model + SQLite store · `area: core`, `size: M`
  → `core/src/tasks.rs`: Task {id, request, state, agent, created, updated, result}; states `queued → planning → waiting_for_you → running → checking → done | failed | cancelled`; stored in `~/Library/Application Support/Friday/core.db` (Linux: `~/.local/share/friday/`). **Done when** state transitions are tested and illegal ones rejected.
- [x] **T10** `fridayd task add | list | show | cancel` · `area: core`, `size: S`
  → CLI over the store. **Done when** a task survives a restart.

## Wed 9 Dec
- [x] **T11** Runner: one headless agent in its own folder · `area: core`, `size: M`
  → Spawn the agent from the catalog with the prompt, working dir `~/Friday/tasks/<id>/`, stream stdout to `task.log`. **Done when** a fake agent script is run end-to-end in a test.
- [x] **T12** Runner: timeout and cancel · `area: core`, `size: S`
  → Default 30 min, cancel kills the process tree. **Done when** tested with a sleeping fake agent.

## Thu 10 Dec
- [x] **T13** Claude Code output parser · `area: core`, `size: S`
  → Parse `stream-json`: final text, cost/usage, errors, and "limit reached". **Done when** tests use recorded sample lines.
- [x] **T14** Output capture for OpenCode, Qwen Code, Gemini, Ollama · `area: core`, `size: S`
  → Plain text result + "limit reached" detection per tool. **Done when** tests pass.

## Fri 11 Dec
- [x] **T15** Router v1 · `area: core`, `area: ai`, `size: M`
  → Pure function: (task type, privacy, detected agents, limits) → ranked agents + one-line reason. Private → local only; >80% limit → avoid that agent. **Done when** a table of test cases passes.
- [x] **T16** Fallback chain · `area: core`, `size: S`
  → If an agent fails or hits its limit, hand the task to the next one, keeping the work folder. **Done when** tested with two fake agents.

## Sat 12 Dec
- [x] **T17** Parallel queue (max 3) with git worktrees · `area: core`, `size: M`
  → Tasks on the same repo get separate worktrees. **Done when** three fake tasks run at once without clashing.
- [x] **T18** `fridayd run "<request>"` end to end · `area: core`, `size: S`
  → request → route → run → result, printed live. **Done when** it works with a fake agent and (manually) with Claude Code.

## Sun 13 Dec
- [x] **T19** Prompt Forge: load playbooks · `area: ai`, `size: M`
  → Read `ai/playbooks/*.md` (YAML header + template), match by triggers, fill `{{fields}}`, list missing details. **Done when** "build me a website for a coffee shop" produces the full website brief.
- [x] **T20** Playbooks: coding task + bug fix · `area: ai`, `size: S`
- [x] **T21** Playbooks: research + deploy (local Arch via Tailscale, Vercel, Cloudflare) · `area: ai`, `size: S`

## Mon 14 Dec
- [x] **T22** Secrets vault · `area: core`, `area: privacy`, `size: M`
  → `keyring` crate: macOS Keychain / Linux Secret Service. `fridayd secret set|list|delete` (values are never printed). Prompts refer to `vault:<name>`. **Done when** tests pass with a mock store.
- [x] **T23** Redaction · `area: core`, `area: privacy`, `size: S`
  → Mask vault values and common key patterns (`sk-…`, `ghp_…`, JWTs) in logs and results. **Done when** tests pass.

## Tue 15 Dec
- [x] **T24** Approval gates · `area: core`, `area: privacy`, `size: M`
  → Deploy, spend, delete outside the task folder, install, push to main, first key use, new host → task waits in `waiting_for_you`; `fridayd approve|reject <id>`. **Done when** tested.
- [x] **T25** Audit log · `area: core`, `area: privacy`, `size: S`
  → JSONL of every action, 30-day rotation, secrets redacted. **Done when** tested.

## Wed 16 Dec
- [x] **T26** Gatekeeper network design · `area: core`, `area: privacy`, `size: S`, `decision`
  → Doc: how agents' traffic is routed through Friday (local proxy + per-agent allowlist), learning mode, what can and can't be enforced on macOS. **Done when** the doc is in `docs/`.
  Note: written as [GATEKEEPER.md](GATEKEEPER.md). Decided 13 Dec: proxy + sandbox-exec, 2-week learning mode, registries allowed during installs, no Network Extension for now.
- [x] **T27** Notifications via ntfy · `area: core`, `size: S`
  → `core/src/notify.rs` + setup guide for ntfy on the Arch laptop over Tailscale. (Uses the network, so it goes through the gatekeeper.) **Done when** the message format is tested; manual test on your phone after 19 Dec.

## Thu 17 Dec
- [x] **T28** Study mode · `area: core`, `size: S`
  → Only approvals and failures notify; everything else waits for the daily summary. **Done when** tested.
- [x] **T29** Daily summary · `area: core`, `size: S`
  → Tasks done/failed/waiting, limits left. **Done when** the text is tested.

## Fri 18 Dec
- [x] **T30** Friday brain: Ollama client + intent JSON · `area: ai`, `size: M`
  → Call Ollama on `127.0.0.1:11434` with `ai/prompts/system.md`, parse the JSON. **Done when** a mock server test passes.
- [x] **T31** Eval runner + 100 phrases (EN / HI / Hinglish) · `area: ai`, `size: S`
  → `fridayd eval ai/eval/phrases.jsonl` prints accuracy (skips if Ollama is missing). **Done when** it prints a score.

## Sat 19 Dec: last exam day 🎓
- [x] **T32** Local API · `area: core`, `size: S`
  → HTTP on `127.0.0.1` only (Tailscale later): tasks, status, approve. **Done when** tested.
- [x] **T33** Mac app ↔ Core link design + update PRIVACY.md · `area: core`, `area: privacy`, `size: S`
  → How the sandboxed app talks to Core (XPC helper via SMAppService), and the honest new privacy text. **Done when** both docs are updated.

## Sat 12 Dec: extras from design §11
- [x] **T46** Usage-aware autopilot · `area: core`, `size: S`
  → Big jobs wait for the Claude limit to reset when it is above 80%; small jobs and free/local agents run now. **Done when** the "run now or at <time>" decision is tested.
- [x] **T47** Spending guard · `area: core`, `area: privacy`, `size: S`
  → A monthly budget for paid API use (from each run's reported cost). At 80% Friday warns; at 100% paid runs wait for your approval. **Done when** tested.

## Sun 13 Dec: extras from design §11
- [x] **T48** Habits · `area: core`, `size: S`
  → Notice requests you repeat (3+ times in 30 days) and offer to save them as one shortcut. **Done when** detection is tested.
- [x] **T49** Exam/study planner · `area: core`, `size: S`
  → `fridayd plan`: from `exams.txt` (`YYYY-MM-DD Subject` per line), a day-by-day revision plan up to each exam; the day before an exam is for that subject. **Done when** the plan is tested.

## Sun 13 Dec: your request
- [x] **T50** Reply language: English or Haryanvi · `area: ai`, `size: S`
  → Friday understands English, Hindi and Hinglish whatever you pick, and replies in the language you choose: `fridayd language english|haryanvi`. Hinglish and Hindi are defined but switched off for now. Only the reply text changes; commands, app names and agent briefs stay in English. The picker in the Mac app comes with T38.

## Mon 14 Dec: extras from design §11
- [x] **T51** Watch folders · `area: core`, `size: S`
  → Rules like "a `.dmg` in Downloads → install it (with approval)", "a `.pdf` in Inbox → summarise it (private, local AI)". Friday spots new files since its last look and turns each match into a task request. **Done when** matching and "new since last look" are tested.
- [x] **T52** Cross-AI second opinion · `area: core`, `area: ai`, `size: S`
  → For important answers, compare two AIs' answers: how much they agree, and the points only one of them made. **Done when** the comparison is tested.

## Tue 15 Dec: extras from design §11
- [x] **T53** Morning briefing · `area: core`, `size: S`
  → `fridayd briefing`: what finished or failed overnight, what waits for you, today's revision from the study plan, and limits left. (Calendar and unread counts join when the Mac app links to Core, T38.) **Done when** the text is tested.
- [x] **T54** Review before push · `area: core`, `area: ai`, `size: S`
  → `fridayd review [repo]`: quick local checks on the changes not yet on `main` (secrets, debug prints, new TODOs, huge files) plus a review request for a free or local AI. **Done when** the checks and the request are tested.

## Wed 16 Dec: extras
- [x] **T55** Device actions over Tailscale · `area: core`, `size: S`
  → Understand "start the Arch server", "what's using my Mac", "lock my iPad": which device, which action, and whether it needs your approval (power actions always do). **Done when** the parsing table is tested. (Running them over Tailscale comes with T41.)
- [x] **T56** Training data export · `area: ai`, `size: S`
  → `fridayd export-training`: turns `ai/eval/phrases.jsonl` (and, opt-in, your past requests) into MLX chat-format JSONL split 80/10/10 into train/valid/test, with secrets masked. Step 1 of `ai/training/README.md`. **Done when** the format and split are tested.

## Thu 17 Dec: towards the Arch server (design §11.10, T41)
- [x] **T57** App list · `area: core`, `size: S`
  → `apps.txt` lists your apps (name, address, start/stop commands); Friday understands "open my expense tracker", "stop the coffee site", "is my tracker running?". **Done when** parsing and matching are tested.
- [x] **T58** Where a task runs: Mac or Arch server · `area: core`, `size: S`
  → Pure decision: long or heavy jobs go to the server when it is online; private jobs stay on the Mac unless the server is yours on Tailscale; quick ones stay local. **Done when** the decision table is tested.

## Arch server: Friday's computer for heavy work and your apps (T41 split up)
The Arch laptop runs `fridayd` as a server: it does the heavy computing and hosts your apps. Your Mac, phone or any browser reaches it over Tailscale only (never the public internet). Built on T32 (API), T55 (device actions), T57 (app list) and T58 (Mac or server).
- [x] **T59** Server setup guide + script · `area: core`, `area: release`, `size: S`
  → `server/setup-arch.sh` (idempotent, asks before each step) and `docs/SERVER_SETUP.md`: Tailscale, Docker + compose, Caddy, Ollama, and `fridayd` as a systemd **user** service. **Done when** the script passes `bash -n` and shellcheck in CI. (Running it is T66.)
- [x] **T60** `fridayd serve --tailnet` · `area: core`, `area: privacy`, `size: S`
  → Also listen on the machine's Tailscale address (100.64.0.0/10 only, refused otherwise), same token, and accept that address as `Host`. **Done when** the address check and the Host rule are tested.
- [x] **T61** Send a task to the server · `area: core`, `size: M`
  → `fridayd run --on server "<request>"` and automatic placement (T58): the Mac posts the task to the server's API, follows its live output, and gets the result. **Done when** tested against a local mock server.
- [x] **T62** Run your apps on the server · `area: core`, `size: S`
  → Start/stop/restart from `apps.txt` through the runner (with timeout and audit), and "is it up?" by an HTTP check of its address. **Done when** tested with fake commands and a mock HTTP app.
- [x] **T63** `fridayd server status` · `area: core`, `size: S`
  → Online or not, load, free memory and disk, Ollama models, which apps are up. **Done when** the text is tested.
- [x] **T64** Caddy config from `apps.txt` · `area: core`, `size: S`
  → Generate a Caddyfile that serves each app at `http://<server>:<port>` on the Tailscale interface only. **Done when** the generated file is tested.
- [x] **T65** Deploy a project to the server · `area: core`, `size: M`
  → Copy the task folder to the server over Tailscale SSH, `docker compose up -d`, add it to `apps.txt`, check it responds. Always asks you first (`deploy` gate). **Done when** tested with a local fake server folder.
- [ ] **T66** ⏸ Set up the Arch laptop for real · `size: S` · needs you
  → Run `server/setup-arch.sh` on the laptop, join Tailscale, then from the Mac: `fridayd server connect http://<address>:7341`, `fridayd server status`, `fridayd run --on server "what is 2+2?"`, open one app. ⏸ until you are at the laptop.

## Tue 22 Dec: extras
- [x] **T67** `fridayd server connect` · `area: core`, `size: S`
  → One command on the Mac to link it to the server: saves the address in `server.txt`, asks for the token without showing it and stores it in the vault as `vault:friday-server`, then checks the server answers. Makes T66 two steps shorter. **Done when** tested against a local server.
- [x] **T68** Haryanvi training examples · `area: ai`, `size: S`
  → `fridayd export-training` also writes each phrase with a Haryanvi reply (system prompt + "Reply language: Haryanvi"), so the fine-tuned model learns both reply styles. **Done when** the Haryanvi rows are tested.

---

## After 19 Dec (needs your Mac, or you)
- [ ] **T34** Install Ollama + `qwen2.5:7b-instruct` on the MacBook, run the eval for real
- [x] **T35** Mini orb in the centre + Right Option double-tap / press-again flow (updates existing Voice-1)
  → A hands-free spoken conversation, not dictation: Friday greets, listens, answers aloud, and listens again until you press Right Option once or say "goodbye".
- [x] **T36** On-device speech-to-text, English + Hindi (updates Voice-2)
  → Uses Apple's on-device `SpeechTranscriber`, not WhisperKit, because Friday has no network to download Whisper models. `SpeechTranscribing` is the seam where WhisperKit could go. Hindi needs a one-time model download by macOS (Settings → Voice). Friday turns Hindi speech into text, but its commands are still English, so most Hindi requests are not understood yet.
- [x] **T37** Calm spoken replies (already done on `main` in #89: Voice-3)
- [x] **T38** Mac app shows the task queue, agents and limits from Core
  → Approve and reject over local XPC. Turn Core on with `Mac/Scripts/core-agent.sh on` (needs the "Friday Local Signing" identity). Differences from the design are in [CORE_LINK.md](CORE_LINK.md). The language picker (T50) is not in the app yet.
- [x] **T39** MLX LoRA fine-tune of Qwen 3.5 4B → `friday-4b` ([how](../ai/training/README.md))
  → 3,747 checked examples, 10 rounds. On `ai/eval`: 80/100 (untrained qwen3.5:4b 52, qwen2.5:7b 3), 192/202 on the unseen test split, about 2 s per answer. Now the Mac's default brain; the Arch laptop keeps qwen2.5, since MLX models cannot be built there. Still weak: private work it should delegate (medical, bank) sometimes becomes a web search, "Spotify chalao" plays instead of opening, vague requests are delegated instead of asked about, and Haryanvi replies are often poor.
  → Round 3 (English only, 57 skills, 5,559 examples): 56/61 English phrases (was 49), 54/63 on new commands (was 25), 232/271 unseen (was 208). Still weak: seconds in timers, "which program is eating my RAM", server status against app status, and research read as a web search. Core and the app now correct these four, and private requests read as a web search, with fixed rules. The eval does not measure those rules yet.
- [x] **T40** Project memory + import from CLAUDE.md / AGENTS.md / QWEN.md / GEMINI.md
- [ ] **T41** Arch laptop: Core node + Docker/Caddy deploy target over Tailscale (split into T59–T66 above)
- [x] **T42** Antigravity driver (open the app and paste the prompt)
- [ ] **T43** Knowledge notes from `ai/knowledge/complete-engineer-roadmap.md` (one section at a time)
  → 16 notes so far, matched into Prompt Forge briefs (`fridayd knowledge`). Next section: Part 7, AI inside a website.
- [ ] **T44** Android app skeleton (Kotlin): notifications + approve/reject
  → Built in `Android/`, with its own CI. Left: try it on the phone.
- [x] **T45** Web dashboard for iPad/Windows (TypeScript), served by Core over Tailscale
- [ ] **T69** Connect the approval gates and the budget to agent runs · `area: core`, `area: privacy`
  → Today only `fridayd server deploy` and app installs wait for you. What an AI agent installs, deletes, spends or pushes does not, and the budget never stops a run. **Done when** a fake agent that tries each one is stopped until you approve.
- [ ] **T70** Skills in the app · `area: ai`
  → Built: timers, calendar and reminders, notes, Trash, brightness, Bluetooth and Focus (through your own shortcuts), briefing, tasks, limits, server, your apps, study mode, priorities, app installs, and prompts for Claude, Antigravity and Stitch. Left: pause and extend a timer; Steam, web search, mail and WhatsApp drafts; trying them on screen in the signed app.
- [ ] Extra ideas: daily briefing, usage-aware autopilot, watch folders, review-before-push, second opinion, screen-aware help, habits, spending guard, study planner ([design §11](FRIDAY_AI_DESIGN.md#11-more-features-to-add-later))

Already on `main`: AI status in the dashboard (#13), "did you mean" (#16), the routing eval (#17), spoken replies (#30). Still open and covered by this plan: #12, #14, #15 (Friday brain, T30), #28 (T35), #29 (T36).
