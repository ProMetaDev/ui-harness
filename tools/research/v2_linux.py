#!/usr/bin/env python3
"""Run v2 corrected tasks fully from Linux /home (no /mnt/x dependency)."""
import json
import os
import subprocess
from pathlib import Path

V2 = Path("/home/fairy/ui-v2")
BENCH = V2 / "bench_repos.py"
UI = "/home/fairy/ui-release040-target/release/ui"
INPUT = V2 / "input"
OUT = Path("/home/fairy/ui-v2-deepseek-linux")
OUT.mkdir(parents=True, exist_ok=True)
repos = [r["name"] for r in json.loads((INPUT / "axios.repos.json").read_text(encoding="utf-8"))]
# derive repo names from input files
repos = sorted(p.name.replace(".repos.json", "") for p in INPUT.glob("*.repos.json"))
only = [x for x in os.environ.get("V2_REPOS", "").split(",") if x.strip()]
if only:
    repos = [r for r in repos if r in only]
seeds = [int(x) for x in os.environ.get("V2_SEEDS", "1,2,3").split(",") if x.strip()]
for seed in seeds:
    for repo in repos:
        cmd = [
            "/usr/bin/python3", str(BENCH),
            "--repos", str(INPUT / (repo + ".repos.json")),
            "--tasks", str(V2 / "corrected-tasks" / (repo + ".json")),
            "--ui", UI, "--only", repo,
            "--provider-cmd", "/home/fairy/ui-v2/deepseek_provider.sh",
            "--model-label", "DeepSeek (v2 corrected, Linux)",
            "--attempts", "1", "--timeout", "900",
            "--out", str(OUT / ("seed%d" % seed) / repo),
        ]
        print("V2", seed, repo, "START", flush=True)
        subprocess.run(cmd, check=False)
