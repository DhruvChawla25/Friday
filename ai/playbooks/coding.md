---
playbook: coding
version: 1
triggers: ["code", "feature", "implement", "refactor", "add", "app", "script", "function", "api", "cli", "program", "कोड"]
default_agent: claude-code
fallback_agents: [opencode, qwen-code, gemini-cli]
needs_approval: [push_to_main, install, delete_outside_task, paid_service]
fields:
  kind: Which project or part of it → the repository this task was started in
  stack: Language and framework → whatever the project already uses
  tests: How to check the work → the project's own test, lint and build commands
---

# Playbook: a coding task

## 1. Ask once (only if unknown; otherwise use the default and say so)
- Which project → default: the repository the task was started in
- Language and framework → default: whatever the project already uses
- How to check the work → default: the project's own test, lint and build commands

## 2. Brief sent to the agent
Make this change in **{{kind}}**, written in {{stack}}.

**Before you start:** read the project's README and any `CLAUDE.md`, `AGENTS.md`, `QWEN.md` or `GEMINI.md`, and follow their rules. Look at how similar code is already written and match it.
**Scope:** do exactly what the request asks. No unrelated refactors, no new dependencies unless they are clearly needed (say why in the report).
**Quality:** small, readable functions; clear names; handle errors instead of ignoring them; no secrets in code (use environment variables and document them in `.env.example`).
**Tests:** add or update tests for the new behaviour, including one edge case. Check with {{tests}}.
**Git:** work on the task's own branch; small commits with clear messages. Never push to `main` and never force-push.

**Done means:**
1. The checks above pass, with the output pasted in the report.
2. A short report: what changed (files), how it was tested, anything left for the user.
3. Nothing outside the task folder or worktree was changed.

## 3. After the agent finishes
- Friday re-runs the checks itself before marking the task done.
- Pushing to `main`, installing software or deleting files outside the task folder waits for your approval.
