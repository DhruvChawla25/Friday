# Friday Core (`fridayd`)

The brain behind Friday. It runs outside the Mac app's sandbox and is the **only** part of Friday that starts other programs or touches the network, always through its gatekeeper. Written in **Rust**, so one binary runs on macOS, Linux (Arch) and Windows.

Design: [`../docs/FRIDAY_AI_DESIGN.md`](../docs/FRIDAY_AI_DESIGN.md).

## Try it

```sh
cd core
cargo run -- agents          # AIs installed on this machine
cargo run -- models          # models they offer (Ollama, OpenCode, Claude Code aliases)
cargo run -- agents --json
cargo test
```

## What exists today
- `src/agents.rs`: the **agent catalog**: Claude Code, OpenCode, Qwen Code, Gemini CLI, Codex, Qoder, Cursor Agent, Copilot CLI, Aider, Ollama, LM Studio, Antigravity. It also detects which are installed, by checking files on disk only, with nothing run and no network.
- `src/models.rs`: **model discovery** (`ollama list`, `opencode models`, Claude Code aliases), with a 5-second timeout per tool.

## Coming next (see [`docs/TASKS.md`](../docs/TASKS.md))
Limits per agent → task queue (SQLite) → headless runs → router → Prompt Forge → gatekeeper → notifications → link to the Mac app.

## Adding a new AI
Add one `AgentSpec` to `CATALOG` in `src/agents.rs` (binary name, app name, headless arguments, strengths, cost) and a test.

- `fridayd status [--json]`: every AI with installed, headless, limit used and cost.
- `fridayd task add|list|show|cancel`: the task store (`FRIDAY_DB` overrides its path).
- `fridayd run "<request>"`: picks the best AI, runs it with fallback, prints its output live.
- `fridayd secret set|list|delete`: secrets in the system keychain; prompts refer to them as `vault:<name>`.
- `fridayd forge "<request>"`: the full brief Prompt Forge builds from `ai/playbooks/`.
- `fridayd knowledge ["<request>"]`: the engineering notes from `ai/knowledge/notes/` that fit a request (at most two); without a request, all of them.
- `fridayd approvals`, `fridayd approve <task>`, `fridayd reject <task>`: answer approval gates.
- `fridayd study on|off|status`: study mode (only approvals and failures notify).
- `fridayd summary`: today's done, failed and waiting tasks, and limits left.
- `fridayd ask "<message>"`: what the local Friday brain (Ollama) thinks you mean.
- `fridayd eval [file]`: score the brain on `ai/eval/phrases.jsonl` (skips without Ollama).
- `fridayd serve [port]`: the local API on 127.0.0.1 (token in `api-token`).
- `fridayd language [english|haryanvi]`: the language Friday replies in (it understands English, Hindi and Hinglish either way).
- `fridayd plan`, `fridayd briefing`, `fridayd budget`: study plan, morning briefing, monthly spending guard.
- `fridayd review [repo] [--ask]`: quick checks on changes not on main; `--ask` has a free or local AI review them.
- Server: `server/setup-arch.sh` sets up the Arch laptop (see `docs/SERVER_SETUP.md`).
- `fridayd server status`, `fridayd run --on server "<request>"`, `fridayd app "<request>"`: use the Friday server and your apps.
