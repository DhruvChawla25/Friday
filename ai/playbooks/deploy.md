---
playbook: deploy
version: 1
triggers: ["deploy", "publish", "host", "go live", "put it online", "vercel", "cloudflare", "tailscale", "डिप्लॉय"]
default_agent: claude-code
fallback_agents: [opencode]
needs_approval: [deploy, new_host, first_key_use, paid_service, buy_domain]
fields:
  kind: What to deploy → the project in the current task folder
  target: Where → local preview on the Arch laptop over Tailscale (no public internet)
  secret: Which key from Friday's vault → none; local deploys need no key
---

# Playbook: deploy a project

## 1. Ask once (only if unknown; otherwise use the default and say so)
- What to deploy → default: the project in the current task folder
- Where → default: **local preview on the Arch laptop over Tailscale**. Vercel or Cloudflare only when you say so.
- Which key → default: none. Cloud deploys use a key you saved with `fridayd secret set`, referred to as `vault:<name>`, never pasted into chat.

## 2. Brief sent to the agent
Deploy **{{kind}}** to {{target}}. Key to use: {{secret}}.

**Before deploying:** the project builds cleanly (`npm run build` or the project's own build), tests pass, and no secret is in the repo (check `.env*` is ignored).
**Local (Arch laptop over Tailscale):** add a `Dockerfile` and `compose.yaml`; serve it behind Caddy on the laptop; reach it at the laptop's Tailscale name (for example `http://arch-laptop:8080`). Never open a port to the public internet.
**Vercel:** `vercel deploy` with the token from the vault in the `VERCEL_TOKEN` environment variable; preview deploy first, production only when the user says "production".
**Cloudflare Pages:** `wrangler pages deploy` with the token from the vault in `CLOUDFLARE_API_TOKEN`; preview first.
**Keys:** read keys only from environment variables Friday provides. Never print a key, write it to a file, or put it in a commit.
**After deploying:** open the URL, check every page or endpoint responds, and roll back if it does not.

**Done means:**
1. The working URL, checked.
2. How to update it next time (one command) and how to roll back.
3. What it costs, if anything (it should be ₹0 for local and free tiers).
