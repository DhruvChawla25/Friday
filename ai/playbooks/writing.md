---
playbook: writing
version: 1
triggers: ["email", "mail", "write a message", "application", "cover letter", "leave letter", "letter", "reply to", "draft", "linkedin post"]
default_agent: claude-code
fallback_agents: [gemini-cli, qwen-code, ollama]
needs_approval: [send_message]
fields:
  tone: Tone → polite and direct; formal for college, offices and companies
  length: Length → as short as it can be while complete (under 150 words for emails)
---

# Playbook: write an email, application or message

## 1. Ask once (only if unknown; otherwise use the default and say so)
- What to write and to whom → default: the message named in the request
- Tone → default: polite and direct; formal for college, offices and companies
- Length → default: as short as it can be while complete (under 150 words for emails)

## 2. Brief sent to the agent
Write what the request above asks for (who it is to and what it must say come from the request). Tone: {{tone}}. Length: {{length}}.

**Voice:** sound like a real person, not a template. Plain words, short sentences, no filler ("I hope this email finds you well"), no exaggeration. Indian English spelling and conventions are fine.
**Structure:** for an email: a clear subject line, a greeting, the point in the first two lines, any details, one clear ask, a short sign-off. For an application or cover letter: who you are, what you want, why you fit (two or three concrete points), the ask.
**Facts:** use only details the request gives. Where something is missing (a date, a name, a number), leave a clear placeholder like `[date]` instead of inventing it.
**Never send anything.** Write a draft only; sending is the user's choice.
**Files:** `draft.md`, with the subject line first when it is an email.

**Done means:**
1. The draft, ready to copy.
2. A list of placeholders to fill in, if any.
3. One alternative opening line, in case the first feels too formal or too casual.
