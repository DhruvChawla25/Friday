---
playbook: research
version: 1
triggers: ["research", "compare", "find out", "summarise", "summarize", "look up", "what is the best", "pros and cons", "sources", "रिसर्च"]
default_agent: gemini-cli
fallback_agents: [claude-code, opencode]
needs_approval: [paid_service]
fields:
  kind: Topic → the subject named in the request
  depth: How deep → a 1-page summary with a short comparison table when it fits
  region: Where it applies → India, prices in ₹, unless the request says otherwise
---

# Playbook: research a topic

## 1. Ask once (only if unknown; otherwise use the default and say so)
- Topic → default: the subject named in the request
- How deep → default: a 1-page summary, with a comparison table when options are compared
- Where it applies → default: India, prices in ₹

## 2. Brief sent to the agent
Research **{{kind}}** and report back as {{depth}}. Assume {{region}}.

**Sources:** use recent, primary or reputable sources (official docs, manufacturers, standards bodies, well-known reviewers). Give the link and date for every fact that matters. Prefer sources from the last 12 months for anything that changes (prices, versions, availability).
**Honesty:** never invent a number, quote or source. If sources disagree, say so and show both. If something cannot be found, write "not found" instead of guessing.
**Structure:** a 3-line answer first, then the details, then a comparison table when options are compared, then "What I would pick and why" in two lines.
**No actions:** do not buy, sign up, or send anything. Research only.

**Done means:**
1. The summary, with sources and dates.
2. A clear recommendation or "it depends on X", with the reason.
3. A list of what could not be confirmed.
