#!/usr/bin/env python3
"""Turn checked examples into MLX chat data: ai/training/build/{train,valid,test}.jsonl.

The system message is exactly what Core sends (friday-4b.md + the reply-language line).
Eval phrases never enter training, and the test split is never trained on.
"""
import collections, json, pathlib, random, re

HERE = pathlib.Path(__file__).resolve().parent
AI, BUILD = HERE.parent, HERE / "build"
KEYS = ["intent", "task_type", "skill", "args", "agent_hint", "needs_approval", "missing", "reply"]
SKILLS = json.loads((AI / "skills.json").read_text())["skills"]
CAP = {}
# English only for now. Two of these words mean the message is Hindi in Roman letters.
HINGLISH = set("hai hain kya karo kar kr mera meri mere mujhe bhai yaar nahi nahin chalao chala kholo khol dikhao batao bata aaj kal abhi wala wali kitna kitne kitni raha rahi rahe kaise kaun kab kyun aur hoga chahiye dena dedo bhejo lagao laga krdo kardo mein ko ka ki ke pe zara jaldi thoda gaana gaane bajao".split())

CLEAR = set("hai hain kya karo kar kardo krdo karna mujhe mera meri nahi nahin chalao kholo dikhao batao bhai yaar band chalu kitna kitne kaise lagao bajao gaana".split()) - {"band"}  # one of these is enough


def is_english(user):
    if re.search(r"[^\x00-\x7F\u2010-\u2026\u20ac\u20b9\u00a3\u00b0]", user):
        return False
    words = set(re.findall(r"[a-z]+", user.lower()))
    return not words & CLEAR and len(HINGLISH & words) < 2
# Rare but important: knowing when not to act. Repeated in the training split only.
REPEAT = {"refuse": 2, "ask_user": 2, "unknown": 2}


def norm(text):
    return re.sub(r"[\W_]+", " ", text.lower()).strip()


def invented(user, reply):
    """A lookup reply may only say it is checking: no numbers, days or months the user did not mention."""
    facts = re.findall(r"\d+|(?:mon|tues|wednes|thurs|satur|sun)day|january|february|april|june|july|august|september|october|november|december|\bno (?:new|unread)\b|\byou have\b", reply.lower())
    return any(f not in user.lower() for f in facts)


def promises_to_send(out):
    """Friday only drafts; a reply must not say that Friday sends or has sent it."""
    return (out["skill"] or "") in ("whatsapp_draft", "mail_draft_reply") and bool(
        re.search(r"\b(?:i|i'll|i will|i can|shall i|should i|me to|to be)\s+(?:send|sent)\b|\b(?:is|been|message|email|reply) sent\b|(?<!before )(?<!for )\bsending\b|\bbhej (?:diy?a|di|raha|dunga|du)\b", out["reply"].lower()))


def system_prompt(lang, model="friday-4b"):
    """Same text as prompt_path + with_reply_language in core/src/brain.rs."""
    name = "friday-4b.md" if model.split(":")[0] == "friday-4b" else "system.md"
    source = (AI.parent / "core/src/language.rs").read_text(encoding="utf-8")
    body = source[source.index("fn instruction"):]
    m = re.search(r"ReplyLanguage::" + lang + r' => \{\s*"((?:[^"\\]|\\.|\\\n)*)"', body)
    line = json.loads('"' + re.sub(r"\\\n\s*", "", m.group(1)) + '"')
    return (AI / "prompts" / name).read_text(encoding="utf-8").rstrip() + "\n\n" + line + "\n"


def main():
    rng = random.Random(42)
    held = {norm(json.loads(l)["text"]) for l in [l for f in sorted((AI / "eval").glob("*.jsonl")) for l in f.read_text(encoding="utf-8").splitlines()] if l.strip()}
    prompts = {l: system_prompt(l) for l in ("English", "Haryanvi")}
    seen, rows, drop = set(held), collections.defaultdict(list), collections.Counter()
    for line in open(HERE / "data/checked.jsonl", encoding="utf-8"):
        r = json.loads(line)
        key, out = norm(r["user"]) or r["user"], r["out"]
        if key in seen:
            drop["duplicate or eval phrase"] += 1
            continue
        if r["area"] == "haryanvi" or not is_english(r["user"]):
            drop["not English"] += 1
            continue
        lang = "English"
        if lang == "English" and re.search(r"[\u0900-\u097F\u0600-\u06FF\u3040-\u30FF\u4E00-\u9FFF]", out["reply"]) and out["task_type"] != "writing":
            drop["reply not in English"] += 1
            continue
        if out["skill"] and SKILLS[out["skill"]]["side"] == "read" and invented(r["user"], out["reply"]):
            drop["lookup reply invents a result"] += 1
            continue
        if promises_to_send(out):
            drop["draft reply promises to send"] += 1
            continue
        seen.add(key)
        rows[r["area"]].append({"messages": [
            {"role": "system", "content": prompts[lang]},
            {"role": "user", "content": r["user"]},
            {"role": "assistant", "content": json.dumps({k: out[k] for k in KEYS}, ensure_ascii=False)}]})
    split = {"train": [], "valid": [], "test": []}
    for area, items in sorted(rows.items()):
        rng.shuffle(items)
        items = items[:CAP.get(area, 10**6)]
        n = max(1, len(items) // 20)
        split["test"] += items[:n]; split["valid"] += items[n:2 * n]; split["train"] += items[2 * n:]
        print(f"{area:<10} {len(items)}")
    split["train"] = [x for x in split["train"] for _ in range(REPEAT.get(json.loads(x["messages"][2]["content"])["intent"], 1))]
    BUILD.mkdir(exist_ok=True)
    for name, items in split.items():
        rng.shuffle(items)
        with open(BUILD / f"{name}.jsonl", "w", encoding="utf-8") as f:
            f.writelines(json.dumps(x, ensure_ascii=False) + "\n" for x in items)
    print({k: len(v) for k, v in split.items()}, "dropped", dict(drop))


if __name__ == "__main__":
    main()
