#!/usr/bin/env python3
"""Merge four reviewer JSON arrays into one 40-row CSV and validate coverage."""
import csv
import json
import sys
from pathlib import Path

DATA = Path("/mnt/x/dsh_ws/ui-research/research/data")
FILES = [Path(p) for p in sys.argv[1:]]
rows = []
for p in FILES:
    data = json.loads(p.read_text(encoding="utf-8"))
    if not isinstance(data, list):
        raise SystemExit(f"{p}: expected JSON array")
    rows.extend(data)

expected = {r["task"] for r in csv.DictReader((DATA / "task_table.csv").open(encoding="utf-8"))}
got = {r["task"] for r in rows}
missing = sorted(expected - got)
extra = sorted(got - expected)
if missing or extra:
    raise SystemExit(f"missing={missing} extra={extra}")

fields = ["task", "V1", "V2", "V3", "V4", "V5", "V6", "label", "evidence"]
rows.sort(key=lambda r: r["task"])
with (DATA / "task_validity_reviewed.csv").open("w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=fields)
    w.writeheader()
    for r in rows:
        w.writerow({k: r.get(k, "") for k in fields})
print("wrote", len(rows), "rows to", DATA / "task_validity_reviewed.csv")
from collections import Counter
print(Counter(r["label"] for r in rows))
