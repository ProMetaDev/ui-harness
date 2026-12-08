#!/usr/bin/env python3
import csv
from pathlib import Path

DATA = Path("/mnt/x/dsh_ws/ui-research/research/data")
base = list(csv.DictReader((DATA / "gpt6_clean40_seed1.csv").open(encoding="utf-8")))
retry = list(csv.DictReader((DATA / "gpt6_retry_protocol.csv").open(encoding="utf-8")))
by_task = {r["task"]: r for r in retry}
merged = [by_task.get(r["task"], r) for r in base]
out = DATA / "gpt6_seed1_merged.csv"
with out.open("w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(base[0].keys()))
    w.writeheader(); w.writerows(merged)
from collections import Counter
print("rows", len(merged), "->", out)
print("status", Counter(r["status"] for r in merged))
print("tv", Counter(r["taskVerify"] for r in merged))
for r in merged:
    if r["status"] != "success":
        print("FAIL", r)
