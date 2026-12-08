#!/usr/bin/env python3
"""Collect GPT-6 per-repo reports into one CSV."""
import csv
import json
import os
from pathlib import Path

ROOT = Path(os.environ.get("GPT6_ROOT", "/home/fairy/gpt6-runs"))
OUT = Path(os.environ.get("GPT6_CSV", "/mnt/x/dsh_ws/ui-research/research/data/gpt6_runs.csv"))
rows = []
for report in sorted(ROOT.glob("seed*/**/report.json")):
    seed = report.relative_to(ROOT).parts[0].replace("seed", "")
    d = json.loads(report.read_text(encoding="utf-8"))
    for repo in d.get("repos", []):
        for t in repo.get("tasks", []):
            r = t.get("run") or {}
            rows.append({
                "seed": seed, "repo": repo.get("name"), "task": t.get("id"),
                "status": t.get("status"),
                "taskVerify": (t.get("taskVerify") or {}).get("rc"),
                "reason": r.get("reason"), "changed": t.get("changedCount"),
                "tokens": r.get("tokens"), "calls": r.get("toolCalls"),
            })
OUT.parent.mkdir(parents=True, exist_ok=True)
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
