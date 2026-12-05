#!/usr/bin/env python3
"""Check that check-script START/END/SIGNATURE constants appear in prompts."""
import ast
import csv
import json
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
EV = ROOT / "out/bench/rc-0.3.1-edit-recovery-r2-modify"
OUT = Path("/mnt/x/dsh_ws/ui-research/research/data")

tasks = json.loads((EV / "tasks.json").read_text(encoding="utf-8"))
rows = []
for t in tasks:
    if t.get("category") != "code-modification":
        continue
    verify = t.get("verify") or ""
    check = Path(verify.split()[-1]) if verify else None
    constants = {}
    if check and check.is_file():
        try:
            tree = ast.parse(check.read_text(encoding="utf-8"))
            for node in tree.body:
                if isinstance(node, ast.Assign) and len(node.targets) == 1:
                    target = node.targets[0]
                    if isinstance(target, ast.Name) and target.id in ("START", "END", "SIGNATURE"):
                        try:
                            constants[target.id] = ast.literal_eval(node.value)
                        except (ValueError, SyntaxError):
                            pass
        except SyntaxError:
            pass
    prompt = t.get("prompt", "")
    missing = [k for k, v in constants.items() if isinstance(v, str) and v and v not in prompt]
    contains = (t.get("expect") or {}).get("contains") or []
    missing_contains = [c.get("text") for c in contains
                        if isinstance(c, dict) and c.get("text") not in prompt]
    rows.append({
        "task": t["id"],
        "START": "yes" if "START" in constants else "no",
        "END": "yes" if "END" in constants else "no",
        "SIGNATURE": "yes" if "SIGNATURE" in constants else "no",
        "missing_from_prompt": "|".join(missing),
        "missing_contains": "|".join(str(x) for x in missing_contains),
    })

path = OUT / "spec_checks.csv"
with path.open("w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
    w.writeheader(); w.writerows(rows)
print("wrote", path, len(rows))
print("rows with missing constants:", sum(bool(r["missing_from_prompt"]) for r in rows))
for r in rows:
    if r["missing_from_prompt"] or r["missing_contains"]:
        print(r)
