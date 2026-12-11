#!/usr/bin/env python3
"""Current-provider control on v1 tasks, one seed."""
import json
import os
import subprocess
from pathlib import Path

V2 = Path("/home/fairy/ui-v2")
BENCH = V2 / "bench_repos.py"
UI = "/home/fairy/ui-release040-target/release/ui"
INPUT = V2 / "input"
SRC = Path("/mnt/x/dsh_ws/harness-v2/out/bench/tasks-final")
TASKS = V2 / "v1-tasks"
OUT = Path("/home/fairy/ui-v1-control")
TASKS.mkdir(parents=True, exist_ok=True)
OUT.mkdir(parents=True, exist_ok=True)
for p in sorted(SRC.glob("*.json")):
    tasks = [t for t in json.loads(p.read_text(encoding="utf-8"))
             if t.get("category") == "code-modification"]
    (TASKS / p.name).write_text(json.dumps(tasks, ensure_ascii=False, indent=2) + "\n",
                                encoding="utf-8")
repos = sorted(p.name.replace(".repos.json", "") for p in INPUT.glob("*.repos.json"))
only = [x for x in os.environ.get("V1_REPOS", "").split(",") if x.strip()]
if only:
    repos = [r for r in repos if r in only]
for repo in repos:
    cmd = [
        "/usr/bin/python3", str(BENCH),
        "--repos", str(INPUT / (repo + ".repos.json")),
        "--tasks", str(TASKS / (repo + ".json")),
        "--ui", UI, "--only", repo,
        "--provider-cmd", "/home/fairy/ui-v2/deepseek_provider.sh",
        "--model-label", "DeepSeek (v1 control)",
        "--attempts", "1", "--timeout", "900",
        "--out", str(OUT / repo),
    ]
    print("V1", repo, "START", flush=True)
    subprocess.run(cmd, check=False)
