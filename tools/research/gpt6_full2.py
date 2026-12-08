#!/usr/bin/env python3
"""GPT-6 relay: 10 repos x 4 modify tasks x 3 seeds, correctly paired."""
import csv
import json
import os
import shutil
import subprocess
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
RELEASE = Path("/mnt/x/dsh_ws/ui-release-v040")
BENCH = RELEASE / "tools/bench_repos.py"
UI = "/home/fairy/ui-release040-target/release/ui"
INPUT = Path("/home/fairy/gpt6-input")
OUT = Path(os.environ.get("GPT6_OUT", "/home/fairy/gpt6-runs"))
OUT.mkdir(parents=True, exist_ok=True)
ROWS = OUT / "gpt6-runs.csv"
ALL_ROWS = []
all_repos = json.loads((INPUT / "all-repos.json").read_text(encoding="utf-8"))
meta = {r["name"]: r for r in all_repos}

SEEDS = [int(x) for x in os.environ.get("GPT6_SEEDS", "1,2,3").split(",") if x.strip()]
ONLY_REPOS = [x for x in os.environ.get("GPT6_REPOS", "").split(",") if x.strip()]
for seed in SEEDS:
    for repo in sorted(meta):
        if ONLY_REPOS and repo not in ONLY_REPOS:
            continue
        repo_json = INPUT / (repo + ".repos.json")
        repo_json.write_text(json.dumps([meta[repo]], ensure_ascii=False), encoding="utf-8")
        before = set((RELEASE / "bench/out").glob("run-*"))
        log = OUT / ("seed%d-%s.log" % (seed, repo))
        cmd = [
            "/usr/bin/python3", str(BENCH),
            "--repos", str(repo_json),
            "--tasks", str(INPUT / (repo + ".tasks.json")),
            "--ui", UI, "--only", repo,
            "--provider-cmd", "/mnt/x/dsh_ws/ui-research/tools/research/gpt6_provider.sh",
            "--model-label", "GPT-6-Astra (relay)",
            "--attempts", "1", "--timeout", "900",
            "--out", str(OUT / ("seed%d" % seed) / repo),
        ]
        print("SEED", seed, repo, "START", flush=True)
        with log.open("w", encoding="utf-8") as f:
            subprocess.run(cmd, stdout=f, stderr=subprocess.STDOUT, check=False)
        # bench_repos writes directly to --out/seedN/repo; use it first.
        report = OUT / ("seed%d" % seed) / repo / "report.json"
        if not report.is_file():
            after = set((RELEASE / "bench/out").glob("run-*"))
            new = sorted(after - before)
            if new:
                dst = OUT / ("seed%d" % seed) / repo
                if dst.exists():
                    shutil.rmtree(dst)
                shutil.copytree(new[-1], dst)
                report = dst / "report.json"
        if not report or not report.is_file():
            print("SEED", seed, repo, "NO_REPORT", flush=True)
            continue
        d = json.loads(report.read_text(encoding="utf-8"))
        rows = []
        for r in d.get("repos", []):
            for t in r.get("tasks", []):
                run = t.get("run") or {}
                rows.append({
                    "seed": seed, "repo": r.get("name"), "task": t.get("id"),
                    "status": t.get("status"),
                    "taskVerify": (t.get("taskVerify") or {}).get("rc"),
                    "reason": run.get("reason"), "changed": t.get("changedCount"),
                    "tokens": run.get("tokens"), "calls": run.get("toolCalls"),
                })
        ALL_ROWS.extend(rows)
        with ROWS.open("w", newline="", encoding="utf-8") as f:
            w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
            w.writeheader(); w.writerows(ALL_ROWS)
        print("SEED", seed, repo, "DONE", len(rows), flush=True)
print("ALL DONE", flush=True)
