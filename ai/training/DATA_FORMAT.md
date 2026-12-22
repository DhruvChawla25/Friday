# Training data format (friday-4b)

Each generator `ai/training/gen/<area>.py` is a standalone Python 3 script (stdlib only, `random.seed(<fixed>)`)
that prints JSONL to stdout, one example per line, in mlx-lm chat format:

{"messages": [{"role": "user", "content": "<what the user says>"},
              {"role": "assistant", "content": "<JSON object exactly as in ai/prompts/system.md, serialized on one line>"}]}

(No system message: train.py adds the system prompt itself.)

Rules for every generator:
- Assistant content must be valid JSON with ALL 8 keys: intent, task_type, skill, args, agent_hint, needs_approval, missing, reply.
- `skill` and `args` must match ai/skills.json exactly (names, arg keys, allowed values).
- Variety matters more than volume: many phrasings per skill (formal, casual, typos, short commands, long rambling
  requests, voice-dictation style without punctuation), and about 25% Hindi (Devanagari) or Hinglish (Roman).
  A few in other languages (Spanish, French, German, Arabic, Japanese). Reply in the same language/script.
- Replies are J.A.R.V.I.S.-style: calm, polite, brief, address the user as "sir". Vary them; no single reply template
  used more than ~3% of the time.
- Use realistic names, apps, songs, courses, dates. Never real phone numbers, emails or secrets.
- No duplicates. Target count is given per area.
- Run `python3 ai/training/gen/<area>.py > ai/training/data/<area>.jsonl` and `python3 ai/training/validate.py ai/training/data/<area>.jsonl` must pass.
