---
playbook: slides
version: 1
triggers: ["presentation", "slides", "slide deck", "pitch deck", "ppt", "powerpoint", "seminar"]
default_agent: claude-code
fallback_agents: [gemini-cli, qwen-code]
needs_approval: [paid_service]
fields:
  audience: Who it is for → your class and teacher
  time: How long you speak → 8 minutes, so about 8 slides
  look: Look → plain white, one accent colour, large text
---

# Playbook: make a presentation

## 1. Ask once (only if unknown; otherwise use the default and say so)
- Who it is for → default: your class and teacher
- How long you speak → default: 8 minutes, so about 8 slides
- Look → default: plain white, one accent colour, large text

## 2. Brief sent to the agent
Make the presentation the request above asks for. Audience: {{audience}}. Length: {{time}}. Look: {{look}}.

**Story:** decide the one thing the audience should remember and put it on the first content slide. Then why it matters, how it works, an example or result, what it cannot do, and a short close.
**Slides:** one idea per slide. The title says the point as a full sentence ("Caching cut the load time in half"), not a label ("Results"). At most 25 words below it. Use a diagram, chart or picture where it explains more than text.
**Speaker notes:** for every slide, what to say in plain spoken sentences, with the time it takes. The times add up to the length above.
**Facts:** use only numbers and quotes with a source, and list the sources on the last slide. Where something is missing (a name, a result, a date), leave a clear placeholder like `[result]` instead of inventing it.
**Pictures:** only your own or freely licensed ones, with credit.
**Files:** `slides.pptx` with the notes inside it, and `questions.md` with five questions the audience may ask and short answers.

**Done means:**
1. Both files open, and no text is cut off or runs off a slide.
2. A list of placeholders to fill in, if any.
3. The one-sentence message of the talk.
