#!/usr/bin/env python3
"""Summarize the run inventory: success, silent failures, validity, flips."""
import csv
import json
from collections import Counter, defaultdict
from pathlib import Path

DATA = Path("/mnt/x/dsh_ws/ui-research/research/data")
rows = list(csv.DictReader((DATA / "runs.csv").open(encoding="utf-8")))
for r in rows:
    r["success"] = r["status"] == "success"
    r["tv_ok"] = r["task_verify"] == "0"
    r["silent"] = r["reason"] == "done" and int(r["changed"] or 0) == 0
    r["budget"] = r["reason"] in ("step_budget", "budget")
    r["answer_only"] = (not r["success"] and r["tv_ok"])
    r["code_fail"] = (not r["success"] and not r["tv_ok"])

by_ds = defaultdict(list)
for r in rows:
    by_ds[r["dataset"]].append(r)

summary = {}
for ds, rs in by_ds.items():
    summary[ds] = {
        "n": len(rs),
        "success": sum(r["success"] for r in rs),
        "task_verify_ok": sum(r["tv_ok"] for r in rs),
        "changed": sum(int(r["changed"] or 0) > 0 for r in rs),
        "silent": sum(r["silent"] for r in rs),
        "answer_only": sum(r["answer_only"] for r in rs),
        "budget": sum(r["budget"] for r in rs),
        "tokens": sum(int(r["tokens"] or 0) for r in rs),
        "calls": sum(int(r["calls"] or 0) for r in rs),
        "reasons": dict(Counter(r["reason"] for r in rs)),
    }

# Cross-run status flip over the three comparable final runs.
final_sets = [
    "deepseek-final-full-38",
    "deepseek-final-full2-37",
    "deepseek-final-full3-40",
]
pivot = defaultdict(dict)
for r in rows:
    if r["dataset"] in final_sets:
        pivot[r["task"]][r["dataset"]] = r["success"]
flips = []
for task, d in sorted(pivot.items()):
    vals = [d.get(ds) for ds in final_sets]
    if None in vals:
        continue
    if any(vals) and not all(vals):
        flips.append({"task": task, "successes": [bool(x) for x in vals]})
stable_pass = sum(1 for d in pivot.values()
                  if all(d.get(x) for x in final_sets))
stable_fail = sum(1 for d in pivot.values()
                  if all(d.get(x) is False for x in final_sets))
complete = sum(1 for d in pivot.values() if all(x in d for x in final_sets))

out = {
    "datasets": summary,
    "cross_run": {
        "runs": final_sets,
        "tasks": complete,
        "stable_pass": stable_pass,
        "stable_fail": stable_fail,
        "flipped": len(flips),
        "flips": flips,
    },
}
(DATA / "summary.json").write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n",
                                   encoding="utf-8")

lines = ["# Run inventory summary", ""]
lines += ["| dataset | n | success | taskVerify | changed | silent | answer-only | budget |",
          "|---|---:|---:|---:|---:|---:|---:|---:|"]
for ds, s in summary.items():
    lines.append("| %s | %d | %d | %d | %d | %d | %d | %d |" % (
        ds, s["n"], s["success"], s["task_verify_ok"], s["changed"],
        s["silent"], s["answer_only"], s["budget"]))
lines += ["", "## Cross-run flips (3 final runs)", ""]
lines += ["Tasks: %d; stable pass: %d; stable fail: %d; flipped: %d" % (
    complete, stable_pass, stable_fail, len(flips))]
if flips:
    lines += ["", "Flipped tasks:", ""]
    for f in flips:
        lines.append("- `%s`: %s" % (f["task"], f["successes"]))
(DATA.parent / "analysis.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
print("\n".join(lines))
