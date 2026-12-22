# Training friday-4b

Friday's own model: Qwen 3.5 4B (4-bit) with a LoRA, trained on a 16 GB MacBook with [MLX](https://github.com/ml-explore/mlx-lm) and run by Ollama. Nothing here runs in CI, and the data stays on your Mac (`data/` and `build/` are git-ignored).

| Step | Command | What it does |
|---|---|---|
| 1. Write | `collect.py write` | Online models in `models.txt` write examples from `skills.json` and `LABELS.md`. Nothing personal is sent |
| 2. Check | `collect.py check` | A different model labels each message without seeing the first label. Only agreements are kept |
| 3. Prepare | `prepare.py` | Drops eval phrases, repeats, invented facts and replies that promise to send a message; splits into train, valid and test |
| 4. Train | `build.py train` | LoRA in short rounds with cool-down breaks. Stop it any time: it carries on from the last finished round |
| 5. Import | `build.py export` | Merges the LoRA and creates `friday-4b` in Ollama |
| 6. Score | `eval.py friday-4b` | The English phrases in `ai/eval/` plus the unseen test split |

`build.py all` runs steps 3 to 6. It needs `~/.friday-train/venv` with `mlx-lm`, and the base model in `~/.friday-train/qwen3.5-4b-4bit` (or `FRIDAY_BASE`).

**The rule:** `friday-4b` becomes the default (`FRIDAY_BRAIN_DEFAULT` in `core/src/models.rs`) only if it scores higher than the current model on the same phrases.

**Languages:** English only for now. `prepare.py` drops Hindi and Hinglish messages; `english.jsonl` tests the commands added in round 3 and the mistakes of round 2.

## Scores
English phrases and the round 3 test split, both rounds scored the same way on the same day. The round 2 model never saw the commands added in round 3, so `phrases` is the fairest row.

| Set | Round 2 | Round 3 |
|---|---|---|
| `phrases.jsonl`, English | 49/61 | **56/61** |
| `english.jsonl`, new commands | 25/63 | **54/63** |
| Unseen test split | 208/271 | **232/271** |

Round 3: 5,559 examples, 14 rounds, about 2 s per answer. To compare before replacing, use `NAME=friday-4b:new build.py export`, then `eval.py friday-4b:new`.

## Good to know
- **One example at a time.** Batches of 2 or more run out of memory on 16 GB.
- **Short prompt.** The trained model gets `ai/prompts/friday-4b.md`; every other model gets the full `system.md`. Core picks by model name, and training uses the same text as Core.
- **No JSON mode.** Ollama's MLX engine can answer 501 to `format: json`, so Core leaves it out for `friday-4b`.
- `fridayd export-training` turns the eval phrases, and your own past requests if you ask, into the same chat format. Each phrase is written twice, with an English and a Haryanvi reply.
