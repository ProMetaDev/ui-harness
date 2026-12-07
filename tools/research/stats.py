#!/usr/bin/env python3
"""Wilson intervals for the paper's aggregate rates."""
import csv
import math
from pathlib import Path

DATA = Path("/mnt/x/dsh_ws/ui-research/research/data")
runs = list(csv.DictReader((DATA / "runs.csv").open(encoding="utf-8")))


def wilson(k, n):
    if n == 0:
        return (0.0, 0.0)
    z = 1.96
    p = k / n
    den = 1 + z * z / n
    mid = (p + z * z / (2 * n)) / den
    half = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / den
    return (max(0.0, mid - half), min(1.0, mid + half))


def row(name, k, n):
    lo, hi = wilson(k, n)
    return f"| {name} | {k}/{n} | {100*k/n:.1f}% | {100*lo:.1f}–{100*hi:.1f}% |"


lines = ["# Wilson 95% intervals", "", "| set | k/n | rate | 95% CI |", "|---|---:|---:|---:|"]
for ds in ["qwen-r2-40", "deepseek-r2b-40", "deepseek-final40-38",
           "deepseek-final-full-38", "deepseek-final-full2-37",
           "deepseek-final-full3-40"]:
    rs = [r for r in runs if r["dataset"] == ds]
    lines.append(row(ds + " success", sum(r["status"] == "success" for r in rs), len(rs)))
    lines.append(row(ds + " taskVerify", sum(r["task_verify"] == "0" for r in rs), len(rs)))
lines += ["", "## Repeated sets", ""]
lines.append(row("flipped repeats success", 13, 19))
lines.append(row("flipped repeats taskVerify", 15, 19))
lines.append(row("stable repeats success", 26, 30))
lines.append(row("stable repeats taskVerify", 30, 30))
lines.append(row("all repeats success", 39, 49))
lines.append(row("all repeats taskVerify", 45, 49))
(DATA / "stats.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
print("\n".join(lines))
