#!/usr/bin/env python3
"""Retry model_error tasks in seed2/3, grouped by repo."""
import csv
import json
import os
import subprocess
from collections import defaultdict
from pathlib import Path

DATA = Path("/mnt/x/dsh_ws/ui-research/research/data")
RELEASE = Path("/mnt/x/dsh_ws/ui-release-v040")
BENCH = RELEASE / "tools/bench_repos.py"
UI = "/home/fairy/ui-release040-target/release/ui"
INPUT = Path("/home/fairy/gpt6-input")
OUT = Path("/home/fairy/gpt6-clean40-retry")
rows = list(csv.DictReader((DATA / "gpt6_clean40_all.csv").open(encoding="utf-8")))
env = dict(os.environ, UI_CHAT_RETRIES="6", UI_CHAT_TIMEOUT_MS="300000")
by_seed = defaultdict(lambda: defaultdict(list))
for r in rows:
    if r["seed"] in ("2", "3") and r["reason"] == "model_error":
        by_seed[r["seed"]][r["repo"]].append(r["task"])
for seed in ("2", "3"):
    for repo, tasks in sorted(by_seed[seed].items()):
        cmd = [
            "/usr/bin/python3", str(BENCH),
            "--repos", str(INPUT / (repo + ".repos.json")),
            "--tasks", str(INPUT / (repo + ".tasks.json")),
            "--ui", UI, "--only", repo, "--task", ",".join(tasks),
            "--provider-cmd", "/mnt/x/dsh_ws/ui-research/tools/research/gpt6_provider.sh",
            "--model-label", "GPT-6-Astra (relay, retry)",
            "--attempts", "1", "--timeout", "900",
            "--out", str(OUT / ("seed" + seed) / repo),
        ]
        print("RETRY", seed, repo, tasks, flush=True)
        subprocess.run(cmd, env=env, check=False)
