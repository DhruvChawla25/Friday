#!/usr/bin/env python3
"""Build friday-4b on a 16 GB Mac: train, fuse, import into Ollama, score.

  build.py train     LoRA in short rounds; stop it any time, it carries on from the last finished round
  build.py export    fuse the adapter and create `friday-4b` in Ollama (Ollama must be running; NAME=friday-4b:new keeps the old one)
  build.py all       prepare + train + export + eval

One example at a time: larger batches run out of memory. Between rounds it lets
the Mac cool down, and waits while the battery is below 40% and not charging.
"""
import json, os, pathlib, re, shutil, subprocess, sys, time

HERE = pathlib.Path(__file__).resolve().parent
BUILD, HOME = HERE / "build", pathlib.Path.home() / ".friday-train"
BASE = pathlib.Path(os.environ.get("FRIDAY_BASE", HOME / "qwen3.5-4b-4bit"))
PY = HOME / "venv/bin/python"
RUN = pathlib.Path(os.environ.get("RUN", HOME / "run"))
NAME = os.environ.get("NAME", "friday-4b")  # e.g. friday-4b:round3, to compare before replacing
ROUND = 400               # examples per round, about 17 minutes
REST = int(os.environ.get("REST", "90"))
EPOCHS = float(os.environ.get("EPOCHS", "1"))
START_LR, END_LR = 1e-4, 2e-5


def sh(*cmd, **kw):
    subprocess.run([str(c) for c in cmd], check=True, **kw)


def out(*cmd):
    return subprocess.run(cmd, capture_output=True, text=True).stdout


def cool_down():
    time.sleep(REST)
    while True:
        batt, therm = out("pmset", "-g", "batt"), out("pmset", "-g", "therm")
        level = re.search(r"(\d+)%", batt)
        low = "Battery Power" in batt and level and int(level.group(1)) < 40
        limit = re.search(r"CPU_Speed_Limit\s*=\s*(\d+)", therm)
        hot = re.search(r"warning level\s*[=:]\s*[1-9]", therm) or (limit and int(limit.group(1)) < 80)
        if not low and not hot:
            return
        print("waiting:", "battery low, please plug in" if low else "Mac is hot", flush=True)
        time.sleep(120)


def train():
    rows = (BUILD / "train.jsonl").read_text(encoding="utf-8").splitlines()
    n = max(1, round(len(rows) * EPOCHS / ROUND))
    order = [rows[i % len(rows)] for i in range(round(len(rows) * EPOCHS))]
    RUN.mkdir(exist_ok=True)
    state = RUN / "state.json"
    done = json.loads(state.read_text())["done"] if state.exists() else 0
    for k in range(done, n):
        shard = order[k * len(order) // n:(k + 1) * len(order) // n]
        data, adapter = RUN / "data", RUN / f"adapter-{k}"
        data.mkdir(exist_ok=True)
        (data / "train.jsonl").write_text("\n".join(shard) + "\n", encoding="utf-8")
        shutil.copy(BUILD / "valid.jsonl", data / "valid.jsonl")
        lr = START_LR + (END_LR - START_LR) * k / max(1, n - 1)
        resume = ["--resume-adapter-file", RUN / f"adapter-{k - 1}/adapters.safetensors"] if k else []
        print(f"round {k + 1}/{n}: {len(shard)} examples, lr {lr:.1e}", flush=True)
        sh("nice", PY, "-m", "mlx_lm", "lora", "--model", BASE, "--train", "--data", data, "--adapter-path", adapter,
           "--iters", len(shard), "--batch-size", 1, "--grad-accumulation-steps", 4, "--num-layers", 16,
           "--learning-rate", lr, "--max-seq-length", 512, "--grad-checkpoint", "--mask-prompt", "--seed", k,
           "--steps-per-report", 50, "--steps-per-eval", 10**6, "--val-batches", 40, "--save-every", 10**6, *resume)
        state.write_text(json.dumps({"done": k + 1, "of": n}))
        if k + 1 < n:
            cool_down()


def export():
    done = json.loads((RUN / "state.json").read_text())["done"]
    fused = RUN / "fused"
    shutil.rmtree(fused, ignore_errors=True)
    sh(PY, "-m", "mlx_lm", "fuse", "--model", BASE, "--adapter-path", RUN / f"adapter-{done - 1}", "--save-path", fused, "--dequantize")
    (RUN / "Modelfile").write_text(f"FROM {fused}\n")
    sh("ollama", "create", NAME, "--quantize", "int4", "-f", RUN / "Modelfile")
    shutil.rmtree(fused)  # 8 GB; Ollama has its own copy


def main():
    step = sys.argv[1] if len(sys.argv) > 1 else ""
    if step not in ("train", "export", "all"):
        sys.exit(__doc__)
    if step == "all":
        sh(sys.executable, "-B", HERE / "prepare.py")
    if step in ("train", "all"):
        train()
    if step in ("export", "all"):
        export()
    if step == "all":
        sh(sys.executable, "-B", HERE / "eval.py", NAME)


if __name__ == "__main__":
    main()
