#!/usr/bin/env python3
"""Inventory benchmark runs into a flat CSV for validity/reliability research.

Reads only existing report.json/progress.json files; calls no model.
"""
import csv
import json
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
BENCH = ROOT / "out/bench"
OUT = Path("/mnt/x/dsh_ws/ui-research/research/data")
OUT.mkdir(parents=True, exist_ok=True)

# dataset label -> directory (progress.json or runs/*/*/report.json)
DATASETS = {
    "qwen-r2-40": BENCH / "rc-0.3.1-edit-recovery-r2-modify",
    "deepseek-r2b-40": BENCH / "deepseek-r2b",
    "deepseek-final40-38": BENCH / "deepseek-final40",
    "deepseek-final-full-38": BENCH / "deepseek-final-full",
    "deepseek-final-full2-37": BENCH / "deepseek-final-full2",
    "deepseek-final-full3-40": BENCH / "deepseek-final-full3",
}


def read_reports(directory):
    progress = directory / "progress.json"
    merged = directory / "progress.merged.json"
    records = None
    for p in (merged, progress):
        if p.is_file():
            d = json.loads(p.read_text(encoding="utf-8"))
            records = d.get("records") or []
            break
    if records is not None:
        for rec in records:
            rp = Path(rec.get("report") or "")
            if rp.is_file():
                yield json.loads(rp.read_text(encoding="utf-8"))
        return
    for rp in sorted((directory / "runs").glob("*/*/report.json")):
        yield json.loads(rp.read_text(encoding="utf-8"))


rows = []
datasets = {}
for label, directory in DATASETS.items():
    if not directory.is_dir():
        continue
    models, versions, count = set(), set(), 0
    for report in read_reports(directory):
        meta = report.get("model") or {}
        ui = report.get("ui") or {}
        models.add(str(meta.get("label") or "").strip() or "unspecified")
        versions.add(str(ui.get("version") or ""))
        for repo in report.get("repos") or []:
            for task in repo.get("tasks") or []:
                run = task.get("run") or {}
                checks = task.get("expect") or {}
                failed_checks = [c.get("check") for c in checks.get("checks", [])
                                 if not c.get("passed")]
                rows.append({
                    "dataset": label,
                    "repo": repo.get("name", ""),
                    "task": task.get("id", ""),
                    "category": task.get("category", ""),
                    "status": task.get("status", ""),
                    "task_verify": (task.get("taskVerify") or {}).get("rc"),
                    "reason": run.get("reason", ""),
                    "changed": task.get("changedCount", 0),
                    "tokens": run.get("tokens") or 0,
                    "calls": run.get("toolCalls") or 0,
                    "failed_checks": "|".join(str(x) for x in failed_checks),
                    "prompt_sha256": task.get("promptSha256", ""),
                    "binary": str(ui.get("bin") or ""),
                    "ui_version": str(ui.get("version") or ""),
                    "model_label": str(meta.get("label") or ""),
                })
                count += 1
    datasets[label] = {
        "directory": str(directory),
        "tasks": count,
        "models": sorted(models),
        "ui_versions": sorted(versions),
    }

csv_path = OUT / "runs.csv"
fields = list(rows[0].keys()) if rows else []
with csv_path.open("w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=fields)
    w.writeheader()
    w.writerows(rows)
(OUT / "datasets.json").write_text(
    json.dumps(datasets, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
print("rows", len(rows), "->", csv_path)
for k, v in datasets.items():
    print(k, v["tasks"], v["models"], v["ui_versions"])
