#!/usr/bin/env python3
import json
from pathlib import Path

V2 = Path("/home/fairy/ui-v2")
SRC = Path("/mnt/x/dsh_ws/ui-research/research/corrected-tasks")
CHECKS = "/home/fairy/ui-v2/corrected-checks"
INPUT = V2 / "input"
INPUT.mkdir(parents=True, exist_ok=True)
for p in sorted(SRC.glob("*.json")):
    if p.name == "manifest.json":
        continue
    tasks = json.loads(p.read_text(encoding="utf-8"))
    for t in tasks:
        if t.get("verify"):
            t["verify"] = t["verify"].replace(
                "/mnt/x/dsh_ws/ui-research/research/corrected-checks", CHECKS)
    (V2 / "corrected-tasks" / p.name).write_text(
        json.dumps(tasks, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

meta = json.loads(Path("/home/fairy/gpt6-input/all-repos.json").read_text(encoding="utf-8"))
for r in meta:
    m = dict(r)
    m["path"] = str(V2 / "bench-repos" / r["name"])
    (INPUT / (r["name"] + ".repos.json")).write_text(
        json.dumps([m], ensure_ascii=False), encoding="utf-8")
print("prepared", len(meta), "repos")
