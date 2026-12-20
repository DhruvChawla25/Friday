---
playbook: bugfix
version: 1
triggers: ["fix", "bug", "crash", "crashes", "error", "broken", "not working", "fails", "failing", "issue", "ठीक"]
default_agent: claude-code
fallback_agents: [opencode, qwen-code, gemini-cli]
needs_approval: [push_to_main, install, delete_outside_task]
fields:
  kind: Which project or part of it → the repository this task was started in
  steps: How to make the bug happen → the steps in the request; if there are none, find them first
  tests: How to check the fix → the project's own test, lint and build commands
---

# Playbook: fix a bug

## 1. Ask once (only if unknown; otherwise use the default and say so)
- Which project → default: the repository the task was started in
- How to make the bug happen → default: work it out from the request and the code
- How to check the fix → default: the project's own test, lint and build commands

## 2. Brief sent to the agent
Find and fix the bug described in the request, in **{{kind}}**.

**Reproduce first:** {{steps}}. Write down the exact steps and what happens versus what should happen. If you cannot reproduce it, stop and report what you tried instead of guessing.
**Find the cause:** read the code path involved, add logging if needed, and name the root cause in one or two sentences. Fix the cause, not the symptom.
**Regression test:** add a test that fails before the fix and passes after it.
**Keep it small:** the smallest change that fixes the cause. No unrelated refactors. Remove any debugging output you added.
**Check:** {{tests}} all pass. Look for the same mistake elsewhere in the code and mention it in the report.
**Git:** work on the task's own branch. Never push to `main` and never force-push.

**Done means:**
1. Steps to reproduce, the root cause, and the fix, in the report.
2. The new regression test, and the passing check output.
3. Anything risky or uncertain called out for the user.
