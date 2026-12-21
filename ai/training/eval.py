#!/usr/bin/env python3
"""Score a model in Ollama the way Core uses it.

  eval.py <model>            English phrases in ai/eval + the unseen test split
Reports valid JSON, intent, skill and fixed-value args, speed, and every miss.
"""
import json, pathlib, sys, time, urllib.request

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from prepare import system_prompt  # noqa: E402
SKILLS = json.loads((HERE.parent / "skills.json").read_text())["skills"]


# Two ways to say the same thing: agent names, and "today" said or left out.
SAME = {"claude": "claude-code", "gemini": "gemini-cli"}


def meaning(skill, key, value):
    if (skill, key) == ("date", "day_offset"):
        return value or 0
    return SAME.get(value, value) if key == "agent" and isinstance(value, str) else value


def ask(model, system, user):
    body = {"model": model, "stream": False, "think": False, "options": {"temperature": 0, "repeat_penalty": 1.1, "num_predict": 600},  # as brain.rs
           
            "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}]}
    if model.split(":")[0] != "friday-4b":  # Ollama's MLX engine has no JSON mode, see brain.rs
        body["format"] = "json"
    req = urllib.request.Request("http://127.0.0.1:11434/api/chat", json.dumps(body).encode(), {"Content-Type": "application/json"})
    t = time.time()
    with urllib.request.urlopen(req, timeout=180) as r:
        text = json.load(r)["message"]["content"]
    try:
        return json.loads(text[text.index("{"):text.rindex("}") + 1]), time.time() - t
    except ValueError:
        return None, time.time() - t


def misses(want, got):
    if not isinstance(got, dict):
        return ["json"]
    bad = [k for k in ("intent", "skill") if k in want and (got.get(k) or None) != want[k]]
    if not bad and want.get("skill"):
        args = got.get("args") or {}
        for k, v in (want.get("args") or {}).items():
            spec = SKILLS[want["skill"]]["args"].get(k, "")
            if ("|" in spec or spec.startswith(("bool", "int", "number"))) and meaning(want["skill"], k, args.get(k)) != meaning(want["skill"], k, v):
                bad.append(f"args.{k}")
    return bad


def main():
    model = sys.argv[1]
    # English only for now: phrases.jsonl also has Hindi and Hinglish.
    sets = {name: [(system_prompt("English", model), p["text"], p) for p in map(json.loads, filter(str.strip, open(HERE.parent / f"eval/{name}.jsonl", encoding="utf-8"))) if p["lang"] == "en"]
            for name in ("phrases", "english")}
    test = HERE / "build/test.jsonl"
    if test.exists():
        sets["test"] = [(system_prompt("Haryanvi" if "Reply language: Haryanvi" in m[0]["content"] else "English", model), m[1]["content"], json.loads(m[2]["content"])) for m in (json.loads(l)["messages"] for l in open(test, encoding="utf-8"))]
    result = {}
    for name, items in sets.items():
        ok, times, wrong, valid = 0, [], [], 0
        for system, user, want in items:
            got, secs = ask(model, system, user)
            times.append(secs); valid += got is not None
            bad = misses(want, got)
            ok += not bad
            if bad:
                wrong.append({"user": user, "bad": bad, "want": {k: want.get(k) for k in ("intent", "skill", "args")}, "got": got})
        times.sort()
        result[name] = {"total": len(items), "passed": ok, "percent": round(100 * ok / len(items), 1), "valid_json": valid, "median_s": round(times[len(times) // 2], 2), "p95_s": round(times[int(len(times) * .95)], 2)}
        print(name, result[name], flush=True)
        result[name]["misses"] = wrong
    out = HERE / "build" / f"eval-{model.replace(':', '_').replace('/', '_')}.json"
    out.parent.mkdir(exist_ok=True)
    out.write_text(json.dumps(result, indent=1, ensure_ascii=False))


if __name__ == "__main__":
    main()
