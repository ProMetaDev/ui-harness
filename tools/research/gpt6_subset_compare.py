#!/usr/bin/env python3
import csv
from pathlib import Path

DATA = Path("/mnt/x/dsh_ws/ui-research/research/data")
gpt = list(csv.DictReader((DATA / "gpt6_subset_seed1.csv").open(encoding="utf-8")))
runs = list(csv.DictReader((DATA / "runs.csv").open(encoding="utf-8")))
final = {"deepseek-final-full-38", "deepseek-final-full2-37", "deepseek-final-full3-40"}
lines = ["# GPT-6 subset vs DeepSeek final runs", "",
         "| task | DeepSeek (3 runs) | GPT-6 | GPT reason |",
         "|---|---:|---:|---|"]
ds_total = 0
for g in gpt:
    ds = [r for r in runs if r["task"] == g["task"] and r["dataset"] in final]
    k = sum(r["status"] == "success" for r in ds)
    ds_total += k
    lines.append(f"| {g['task']} | {k}/{len(ds)} | {g['status']} | {g['reason']} |")
lines += ["", f"DeepSeek final-run successes on these 10: {ds_total}/30; GPT-6 subset: 6/10 strict, 10/10 taskVerify."]
(DATA / "gpt6_subset_note.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
print("\n".join(lines))
