#!/usr/bin/env python3
import csv
from pathlib import Path

DATA = Path("/mnt/x/dsh_ws/ui-research/research/data")
base = list(csv.DictReader((DATA / "gpt6_clean40_all.csv").open(encoding="utf-8")))
seed1 = list(csv.DictReader((DATA / "gpt6_seed1_merged.csv").open(encoding="utf-8")))
retry = list(csv.DictReader((DATA / "gpt6_retry_seeds.csv").open(encoding="utf-8")))
m1 = {r["task"]: r for r in seed1}
mr = {(r["seed"], r["task"]): r for r in retry}
out_rows = []
for r in base:
    if r["seed"] == "1":
        out_rows.append(m1.get(r["task"], r))
    else:
        out_rows.append(mr.get((r["seed"], r["task"]), r))
out = DATA / "gpt6_seed123_merged.csv"
with out.open("w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(base[0].keys()))
    w.writeheader(); w.writerows(out_rows)
from collections import Counter
print("rows", len(out_rows), "->", out)
for seed in ("1", "2", "3"):
    rs = [r for r in out_rows if r["seed"] == seed]
    print("seed", seed, "n", len(rs),
          "success", sum(r["status"] == "success" for r in rs),
          "tv", sum(r["taskVerify"] == "0" for r in rs))
print("status", Counter(r["status"] for r in out_rows))
print("tv", Counter(r["taskVerify"] for r in out_rows))
