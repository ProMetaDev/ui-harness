#!/usr/bin/env python3
"""Run corrected v2 tasks with DeepSeek, 3 seeds."""
import json
import os
import subprocess
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
RELEASE = Path("/mnt/x/dsh_ws/ui-release-v040")
BENCH = RELEASE / "tools/bench_repos.py"
UI = "/home/fairy/ui-release040-target/release/ui"
INPUT = Path("/home/fairy/gpt6-input")
TASKS = Path("/mnt/x/dsh_ws/ui-research/research/corrected-tasks")
OUT = Path("/home/fairy/ui-v2-deepseek")
OUT.mkdir(parents=True, exist_ok=True)
repos = json.loads((INPUT / "all-repos.json").read_text(encoding="utf-8"))
meta = {r["name"]: r for r in repos}
seeds = [int(x) for x in os.environ.get("V2_SEEDS", "1,2,3").split(",") if x.strip()]
for seed in seeds:
    for repo in sorted(meta):
        repo_json = INPUT / (repo + ".repos.json")
        repo_json.write_text(json.dumps([meta[repo]], ensure_ascii=False), encoding="utf-8")
        cmd = [
            "/usr/bin/python3", str(BENCH),
            "--repos", str(repo_json),
            "--tasks", str(TASKS / (repo + ".json")),
            "--ui", UI, "--only", repo,
            "--provider-cmd", "/mnt/x/dsh_ws/ui-research/tools/research/deepseek_provider.sh",
            "--model-label", "DeepSeek (v2 corrected)",
            "--attempts", "1", "--timeout", "900",
            "--out", str(OUT / ("seed%d" % seed) / repo),
        ]
        print("V2", seed, repo, "START", flush=True)
        subprocess.run(cmd, check=False)
