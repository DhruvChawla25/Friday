#!/usr/bin/env python3
"""Validate friday-4b training JSONL files against ai/skills.json. Exit 1 on any error."""
import json, sys, collections, pathlib

ROOT = pathlib.Path(__file__).resolve().parents[1]
SKILLS = json.loads((ROOT / "skills.json").read_text())["skills"]
KEYS = ["intent", "task_type", "skill", "args", "agent_hint", "needs_approval", "missing", "reply"]
INTENTS = {"system_action", "delegate", "answer", "ask_user", "refuse", "unknown"}
TASKS = {"coding", "website", "research", "quick_question", "system", "private", "writing", "planning", "other"}


def check(path):
    errors, seen, replies, n = [], set(), collections.Counter(), 0
    for i, line in enumerate(open(path, encoding="utf-8"), 1):
        if not line.strip():
            continue
        n += 1
        where = f"{path}:{i}"
        try:
            ex = json.loads(line)
            msgs = ex["messages"]
            assert [m["role"] for m in msgs] == ["user", "assistant"], "roles must be user, assistant"
            user, out = msgs[0]["content"].strip(), json.loads(msgs[1]["content"])
        except Exception as err:  # noqa: BLE001
            errors.append(f"{where}: bad example ({err})")
            continue
        if not user:
            errors.append(f"{where}: empty user text")
        if user.lower() in seen:
            errors.append(f"{where}: duplicate user text")
        seen.add(user.lower())
        if list(out) != KEYS and set(out) != set(KEYS):
            errors.append(f"{where}: keys must be exactly {KEYS}")
            continue
        if out["intent"] not in INTENTS:
            errors.append(f"{where}: bad intent {out['intent']}")
        if out["task_type"] not in TASKS:
            errors.append(f"{where}: bad task_type {out['task_type']}")
        if out["intent"] == "system_action":
            spec = SKILLS.get(out["skill"])
            if spec is None:
                errors.append(f"{where}: unknown skill {out['skill']}")
            elif not isinstance(out["args"], dict) or set(out["args"]) - set(spec["args"]):
                errors.append(f"{where}: args {out['args']} not allowed for {out['skill']}")
        elif out["skill"] is not None:
            errors.append(f"{where}: skill must be null unless intent is system_action")
        if not isinstance(out["needs_approval"], bool) or not isinstance(out["missing"], list):
            errors.append(f"{where}: needs_approval must be bool and missing a list")
        if not isinstance(out["reply"], str) or not out["reply"].strip():
            errors.append(f"{where}: empty reply")
        replies[out["reply"]] += 1
    top = replies.most_common(1)
    if n and top and top[0][1] / n > 0.05 and n > 100:
        errors.append(f"{path}: reply used too often ({top[0][1]}x): {top[0][0]!r}")
    return n, errors


total, bad = 0, []
for p in sys.argv[1:]:
    n, errs = check(p)
    total += n
    bad += errs
for e in bad[:40]:
    print(e)
print(f"{total} examples, {len(bad)} errors")
sys.exit(1 if bad else 0)
