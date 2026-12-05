# Training (starts after 19 Dec)

Fine-tuning runs on the MacBook (16 GB) with **MLX** (`mlx-lm`). Nothing here runs in CI.

Plan:
1. Collect data: `ai/eval/*.jsonl` + your own phrases + (opt-in) Friday logs, with secrets and personal text removed.
2. Split 80/10/10 into train/valid/test.
3. LoRA fine-tune `Qwen2.5-7B-Instruct` (4-bit) with `mlx_lm.lora`, rank 8, about 1,000 steps.
4. Score on `ai/eval/` before and after. Keep the new model only if it scores higher.
5. Fuse the adapter, convert to GGUF, load into Ollama as `friday-7b-v0`.
