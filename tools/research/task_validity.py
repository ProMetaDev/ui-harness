#!/usr/bin/env python3
"""Extract task/check metadata and simple validity flags."""
import csv
import json
import re
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
EV = ROOT / "out/bench/rc-0.3.1-edit-recovery-r2-modify"
OUT = Path("/mnt/x/dsh_ws/ui-research/research/data")

tasks = json.loads((EV / "tasks.json").read_text(encoding="utf-8"))
mods = [t for t in tasks if t.get("category") == "code-modification"]
rows = []
for t in mods:
    expect = t.get("expect") or {}
    prompt = t.get("prompt", "")
    verify = t.get("verify") or ""
    check_path = Path(verify.split()[-1]) if verify else None
    check = check_path.read_text(encoding="utf-8", errors="replace") if check_path and check_path.is_file() else ""
    answers = expect.get("answer_contains") or []
    hidden = [a for a in answers if str(a) not in prompt]
    compilers = []
    for name in ("rustc", "node", "python3", "gcc", "cc"):
        if name in check:
            compilers.append(name)
    notes = []
    if t["id"] == "click-m01-shell_quote":
        notes.append("prompt says empty -> \"\" but check expects ''")
    if "cfg" in check and "feature" in check:
        notes.append("check compiles without feature cfg")
    if expect.get("no_extra_changes"):
        notes.append("extra files fail")
    rows.append({
        "task": t["id"],
        "repo": t.get("repo", ""),
        "answer_contains_hidden": "|".join(hidden),
        "answer_min_chars": expect.get("answer_min_chars", ""),
        "compilers": "|".join(compilers),
        "check_exists": bool(check),
        "no_extra_changes": bool(expect.get("no_extra_changes")),
        "max_steps": t.get("max_steps", ""),
        "max_tokens": t.get("max_tokens", ""),
        "notes": "; ".join(notes),
    })

path = OUT / "task_validity.csv"
with path.open("w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
    w.writeheader()
    w.writerows(rows)
print("wrote", path, len(rows))
for r in rows:
    if r["answer_contains_hidden"] or r["notes"]:
        print(r)
