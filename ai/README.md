# Friday AI

Friday's own intelligence. It **understands** you (English, basic Hindi, Hinglish), **decides** which AI agent should do the work, and **writes the prompt** that agent gets. The heavy lifting is delegated; Friday's job is to understand, decide and guard.

Design: [`../docs/FRIDAY_AI_DESIGN.md`](../docs/FRIDAY_AI_DESIGN.md) §7.

| Folder | What is in it |
|---|---|
| `prompts/` | Friday's system prompt and the prompt templates Core sends to the model |
| `playbooks/` | Prompt Forge checklists: how to turn a one-line request into a complete brief (one file per kind of task) |
| `knowledge/` | What Friday should know as an engineer. Starts from the 831-topic [complete engineer roadmap](knowledge/complete-engineer-roadmap.md); each topic later becomes a short note or a playbook |
| `eval/` | Evaluation sets: phrase → expected intent and agent. Every model is scored on these |
| `training/` | Builds `friday-4b`, Friday's own model (MLX LoRA on the Mac) |

## Model phases
1. **Now:** Qwen 2.5 7B Instruct (4-bit, ~4.7 GB) through Ollama on the 16 GB MacBook.
2. **Next:** `friday-4b`, a LoRA fine-tune of Qwen 3.5 4B. It becomes the default only if it scores higher ([training](training/README.md)).
3. **2027:** distil into Friday's own small model (1–3 B) that also runs on the phone.

## Rules for the model
- Always end in an **action**: run a skill, delegate to an agent, ask the user, or answer in 1–2 factual lines.
- Never invent results. Report only what a tool or agent actually returned.
- Never put a secret (API key, token, password) in a prompt.
- Big decisions (deploy, money, delete, new network host, first use of a key) → ask the user.
