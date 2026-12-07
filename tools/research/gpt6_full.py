#!/usr/bin/env python3
"""GPT-6-Astra relay: 40 tasks x 3 seeds, one report per seed."""
import csv
import json
import shutil
import subprocess
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
RELEASE = Path("/mnt/x/dsh_ws/ui-release-v040")
BENCH = RELEASE / "tools/bench_repos.py"
UI = "/home/fairy/ui-release040-target/release/ui"
REPOS = Path("/home/fairy/gpt6-input/all-repos.json")
TASKS = Path("/home/fairy/gpt6-input/all-tasks.json")
OUT = Path("/home/fairy/gpt6-runs")
OUT.mkdir(parents=True, exist_ok=True)
ROWS = OUT / "gpt6-runs.csv"
ALL_ROWS = []

for seed in (1, 2, 3):
    before = set((RELEASE / "bench/out").glob("run-*"))
    log = OUT / ("seed%d.log" % seed)
    cmd = [
        "/usr/bin/python3", str(BENCH),
        "--repos", str(REPOS), "--tasks", str(TASKS),
        "--ui", UI,
        "--provider-cmd", "/mnt/x/dsh_ws/ui-research/tools/research/gpt6_provider.sh",
        "--model-label", "GPT-6-Astra (relay)",
        "--attempts", "1", "--timeout", "900",
        "--out", str(OUT / ("seed%d" % seed)),
    ]
    print("SEED", seed, "START", flush=True)
    with log.open("w", encoding="utf-8") as f:
        subprocess.run(cmd, stdout=f, stderr=subprocess.STDOUT, check=False)
    after = set((RELEASE / "bench/out").glob("run-*"))
    new = sorted(after - before)
    report_dir = new[-1] if new else None
    if report_dir:
        dst = OUT / ("seed%d" % seed)
        if dst.exists():
            shutil.rmtree(dst)
        shutil.copytree(report_dir, dst)
        report = dst / "report.json"
    else:
        report = OUT / ("seed%d" % seed) / "report.json"
    if not report.is_file():
        print("SEED", seed, "NO_REPORT", flush=True)
        continue
    d = json.loads(report.read_text(encoding="utf-8"))
    rows = []
    for repo in d.get("repos", []):
        for t in repo.get("tasks", []):
            r = t.get("run") or {}
            rows.append({
                "seed": seed, "task": t.get("id"), "repo": repo.get("name"),
                "status": t.get("status"),
                "taskVerify": (t.get("taskVerify") or {}).get("rc"),
                "reason": r.get("reason"), "changed": t.get("changedCount"),
                "tokens": r.get("tokens"), "calls": r.get("toolCalls"),
            })
    ALL_ROWS.extend(rows)
    with ROWS.open("w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
        w.writeheader()
        w.writerows(ALL_ROWS)
    print("SEED", seed, "DONE", len(rows), flush=True)
print("ALL DONE", flush=True)
