#!/usr/bin/env python3
import csv
import json
from pathlib import Path

ROOT = Path("/home/fairy/gpt6-clean/seed1")
OUT = Path("/mnt/x/dsh_ws/ui-research/research/data/gpt6_subset_seed1.csv")
rows = []
for report in sorted(ROOT.glob("*/report.json")):
    d = json.loads(report.read_text(encoding="utf-8"))
    for repo in d.get("repos", []):
        for t in repo.get("tasks", []):
            r = t.get("run") or {}
            rows.append({
                "task": t.get("id"), "repo": repo.get("name"),
                "status": t.get("status"),
                "taskVerify": (t.get("taskVerify") or {}).get("rc"),
                "reason": r.get("reason"), "changed": t.get("changedCount"),
                "tokens": r.get("tokens"), "calls": r.get("toolCalls"),
            })
with OUT.open("w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
    w.writeheader(); w.writerows(rows)
print("rows", len(rows), "->", OUT)
from collections import Counter
print("status", Counter(r["status"] for r in rows))
print("tv", Counter(r["taskVerify"] for r in rows))
for r in rows:
    if r["status"] != "success":
        print("FAIL", r)
