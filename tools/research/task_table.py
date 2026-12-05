#!/usr/bin/env python3
"""Build a per-task table across the three final runs and qwen baseline."""
import csv
from collections import defaultdict
from pathlib import Path

DATA = Path("/mnt/x/dsh_ws/ui-research/research/data")
rows = list(csv.DictReader((DATA / "runs.csv").open(encoding="utf-8")))
final_sets = [
    "deepseek-final-full-38",
    "deepseek-final-full2-37",
    "deepseek-final-full3-40",
]
by_task = defaultdict(dict)
meta = {}
for r in rows:
    by_task[r["task"]][r["dataset"]] = r
    meta.setdefault(r["task"], r)

out = []
for task, d in sorted(by_task.items()):
    base = meta[task]
    final_vals = [
        (d.get(s, {}).get("status") == "success") if d.get(s) else None
        for s in final_sets
    ]
    final_ok = [v for v in final_vals if v is not None]
    if len(final_ok) == 3:
        if all(final_ok):
            stability = "stable_pass"
        elif not any(final_ok):
            stability = "stable_fail"
        else:
            stability = "flipped"
    else:
        stability = "incomplete"
    out.append({
        "task": task,
        "repo": base["repo"],
        "qwen_success": (
            (d.get("qwen-r2-40", {}).get("status") == "success")
            if d.get("qwen-r2-40") else ""
        ),
        "run1": final_vals[0] if len(final_vals) > 0 else "",
        "run2": final_vals[1] if len(final_vals) > 1 else "",
        "run3": final_vals[2] if len(final_vals) > 2 else "",
        "stability": stability,
        "final3_tv": d.get(final_sets[2], {}).get("task_verify", ""),
        "final3_changed": d.get(final_sets[2], {}).get("changed", ""),
        "final3_reason": d.get(final_sets[2], {}).get("reason", ""),
        "final3_checks": d.get(final_sets[2], {}).get("failed_checks", ""),
    })

path = DATA / "task_table.csv"
with path.open("w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(out[0].keys()))
    w.writeheader()
    w.writerows(out)
print("wrote", path, len(out))
for r in out:
    if r["stability"] != "stable_pass":
        print(r["task"], r["stability"], [r["run1"], r["run2"], r["run3"]],
              "tv", r["final3_tv"], "checks", r["final3_checks"])
