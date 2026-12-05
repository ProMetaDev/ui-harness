#!/usr/bin/env python3
"""Build a 40-task V1-V6 triage table from static checks and final runs.

V1/V2/V3 are static checks. V4/V5 use observed failures. V6 uses the three
final runs. This is a rule-based triage, not a substitute for human review.
"""
import csv
from collections import defaultdict
from pathlib import Path

DATA = Path("/mnt/x/dsh_ws/ui-research/research/data")
runs = list(csv.DictReader((DATA / "runs.csv").open(encoding="utf-8")))
static = {r["task"]: r for r in csv.DictReader((DATA / "task_validity.csv").open(encoding="utf-8"))}
table = {r["task"]: r for r in csv.DictReader((DATA / "task_table.csv").open(encoding="utf-8"))}
final_sets = {
    "deepseek-final-full-38",
    "deepseek-final-full2-37",
    "deepseek-final-full3-40",
}

by_task = defaultdict(list)
for r in runs:
    if r["dataset"] in final_sets:
        by_task[r["task"]].append(r)

rows = []
for task, s in sorted(static.items()):
    rs = by_task.get(task, [])
    budget = any(r["reason"] in ("step_budget", "budget") for r in rs)
    extra = any("no_extra_changes" in (r["failed_checks"] or "") for r in rs)
    answer = any((r["status"] != "success" and r["task_verify"] == "0")
                 for r in rs)
    tv_fail = any(r["task_verify"] != "0" for r in rs)
    stability = table.get(task, {}).get("stability", "incomplete")
    v1 = "fail" if task == "click-m01-shell_quote" else "pass"
    v2 = "concern" if answer else "pass"
    v3 = "pass" if s["check_exists"] == "True" else "fail"
    v4 = "concern" if budget else "pass"
    v5 = "concern" if extra else "pass"
    v6 = {"stable_pass": "pass", "stable_fail": "fail", "flipped": "fail"}.get(
        stability, "not_audited")
    if v1 == "fail":
        label = "invalid"
    elif stability == "flipped":
        label = "unstable"
    elif "concern" in (v2, v3, v4, v5) or v6 == "fail":
        label = "valid_with_caveat"
    else:
        label = "valid"
    notes = []
    if budget:
        notes.append("budget observed")
    if extra:
        notes.append("extra files observed")
    if answer:
        notes.append("answer-only failure observed")
    if tv_fail:
        notes.append("taskVerify failure observed")
    if task == "click-m01-shell_quote":
        notes.append("prompt/check empty-string conflict")
    rows.append({
        "task": task,
        "V1_spec_check": v1,
        "V2_answer_visible": v2,
        "V3_environment": v3,
        "V4_budget": v4,
        "V5_workspace": v5,
        "V6_stability": v6,
        "stability": stability,
        "label": label,
        "compilers": s["compilers"],
        "notes": "; ".join(notes),
    })

out = DATA / "task_validity_full.csv"
with out.open("w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
    w.writeheader()
    w.writerows(rows)
print("wrote", out)
from collections import Counter
print("labels", Counter(r["label"] for r in rows))
for r in rows:
    if r["label"] != "valid":
        print(r["task"], r["label"], r["notes"])
