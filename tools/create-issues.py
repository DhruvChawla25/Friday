#!/usr/bin/env python3
# Copyright (c) 2026 Dhruv Chawla · SPDX-License-Identifier: MIT
"""Turn docs/TASKS.md into GitHub issues (one per task), skipping ones that exist.

Usage:
  tools/create-issues.py            # dry run: print what would be created
  tools/create-issues.py --create   # create missing labels and issues with `gh`
"""
import json, re, subprocess, sys
from pathlib import Path

REPO = "DhruvChawla25/Friday"
TASKS = Path(__file__).resolve().parent.parent / "docs" / "TASKS.md"
LINE = re.compile(r"^- \[( |x)\] \*\*(T\d+)\*\* (.+?)(?: · (.+))?$")
NEW_LABELS = {"area: core": "5319e7", "friday-ai": "fbca04"}


def parse(text):
    tasks, day = [], ""
    for raw in text.splitlines():
        if raw.startswith("## "):
            day = raw[3:].strip()
            continue
        m = LINE.match(raw)
        if m:
            done, tid, title, labels = m.groups()
            tasks.append({"id": tid, "title": f"{tid}: {title.strip()}", "done": done == "x", "day": day,
                          "labels": ["friday-ai"] + [l.strip(" `") for l in (labels or "").split(",") if l.strip()],
                          "body": []})
        elif tasks and raw.startswith("  ") and raw.strip():
            tasks[-1]["body"].append(raw.strip().lstrip("→ ").strip())
    return tasks


def gh(*args, data=None):
    out = subprocess.run(["gh", "api", *args, *(["--input", "-"] if data else [])], input=json.dumps(data) if data else None,
                         capture_output=True, text=True)
    if out.returncode:
        raise SystemExit(f"gh api {' '.join(args)} failed: {out.stdout}{out.stderr}")
    return json.loads(out.stdout or "null")


def main():
    create = "--create" in sys.argv
    tasks = parse(TASKS.read_text())
    if not create:
        for t in tasks:
            print(f"{'✓' if t['done'] else ' '} {t['title']}  [{', '.join(t['labels'])}]")
        print(f"\n{len(tasks)} tasks. Run with --create to open them as issues.")
        return
    existing = {i["title"].split(":")[0] for i in gh(f"repos/{REPO}/issues?state=all&per_page=100", "--paginate")}
    labels = {l["name"] for l in gh(f"repos/{REPO}/labels?per_page=100")}
    for name, color in NEW_LABELS.items():
        if name not in labels:
            gh(f"repos/{REPO}/labels", "-X", "POST", data={"name": name, "color": color})
    for t in tasks:
        if t["id"] in existing:
            continue
        body = "\n\n".join(t["body"]) or "See docs/TASKS.md."
        body += f"\n\n**Planned for:** {t['day']}\n\nPart of the Friday AI plan: `docs/TASKS.md`, `docs/FRIDAY_AI_DESIGN.md`."
        issue = gh(f"repos/{REPO}/issues", "-X", "POST",
                   data={"title": t["title"], "body": body, "labels": t["labels"]})
        if t["done"]:
            gh(f"repos/{REPO}/issues/{issue['number']}", "-X", "PATCH", data={"state": "closed"})
        print(f"#{issue['number']} {t['title']}")


if __name__ == "__main__":
    main()
