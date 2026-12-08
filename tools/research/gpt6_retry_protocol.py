#!/usr/bin/env python3
"""Retry GPT-6 protocol-error tasks with more adapter retries."""
import json
import os
import subprocess
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
RELEASE = Path("/mnt/x/dsh_ws/ui-release-v040")
BENCH = RELEASE / "tools/bench_repos.py"
UI = "/home/fairy/ui-release040-target/release/ui"
INPUT = Path("/home/fairy/gpt6-input")
OUT = Path("/home/fairy/gpt6-clean40-retry")
OUT.mkdir(parents=True, exist_ok=True)
CASES = {
    "axios": ["axios-m01-JoinUrlPath"],
    "jq": ["jq-m01-parse_i64_decimal", "jq-m02-glob_match", "jq-m03-utf8_valid"],
    "json-c": ["json-c-m04-ascii_case_equal"],
    "ripgrep": ["ripgrep-m02-simple_glob_match", "ripgrep-m03-escape_literal"],
}
env = dict(os.environ, UI_CHAT_RETRIES="6", UI_CHAT_TIMEOUT_MS="300000")
for repo, tasks in CASES.items():
    cmd = [
        "/usr/bin/python3", str(BENCH),
        "--repos", str(INPUT / (repo + ".repos.json")),
        "--tasks", str(INPUT / (repo + ".tasks.json")),
        "--ui", UI, "--only", repo, "--task", ",".join(tasks),
        "--provider-cmd", "/mnt/x/dsh_ws/ui-research/tools/research/gpt6_provider.sh",
        "--model-label", "GPT-6-Astra (relay, protocol retry)",
        "--attempts", "1", "--timeout", "900",
        "--out", str(OUT / repo),
    ]
    print("RETRY", repo, tasks, flush=True)
    subprocess.run(cmd, env=env, check=False)
