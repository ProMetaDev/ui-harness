#!/usr/bin/env python3
"""Retry only GPT-6 tasks that failed on relay fetch errors."""
import json
import os
import subprocess
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
RELEASE = Path("/mnt/x/dsh_ws/ui-release-v040")
BENCH = RELEASE / "tools/bench_repos.py"
UI = "/home/fairy/ui-release040-target/release/ui"
INPUT = Path("/home/fairy/gpt6-input")
OUT = Path("/home/fairy/gpt6-runs/seed1-retry")
OUT.mkdir(parents=True, exist_ok=True)
CASES = {
    "express": ["express-m01-ParseSingleRange", "express-m04-ParseTrustProxy"],
    "flask": ["flask-m03-constant_time_equal", "flask-m04-normalize_endpoint"],
    "jq": ["jq-m01-parse_i64_decimal", "jq-m03-utf8_valid", "jq-m04-json_pointer_unescape"],
    "serde": ["serde-m01-utf8_prefix", "serde-m02-json_escape", "serde-m03-parse_decimal_u64"],
}
env = dict(os.environ, UI_CHAT_RETRIES="5", UI_CHAT_TIMEOUT_MS="300000")
for repo, tasks in CASES.items():
    repo_json = INPUT / (repo + ".repos.json")
    cmd = [
        "/usr/bin/python3", str(BENCH),
        "--repos", str(repo_json),
        "--tasks", str(INPUT / (repo + ".tasks.json")),
        "--ui", UI, "--only", repo, "--task", ",".join(tasks),
        "--provider-cmd", "/mnt/x/dsh_ws/ui-research/tools/research/gpt6_provider.sh",
        "--model-label", "GPT-6-Astra (relay, retry)",
        "--attempts", "1", "--timeout", "900",
        "--out", str(OUT / repo),
    ]
    print("RETRY", repo, tasks, flush=True)
    subprocess.run(cmd, env=env, check=False)
