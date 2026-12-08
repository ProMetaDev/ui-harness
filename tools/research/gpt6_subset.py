#!/usr/bin/env python3
"""GPT-6 subset seed: one task per repo, one seed."""
import json
import os
import subprocess
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
RELEASE = Path("/mnt/x/dsh_ws/ui-release-v040")
BENCH = RELEASE / "tools/bench_repos.py"
UI = "/home/fairy/ui-release040-target/release/ui"
INPUT = Path("/home/fairy/gpt6-input")
OUT = Path("/home/fairy/gpt6-clean/seed1")
OUT.mkdir(parents=True, exist_ok=True)
CASES = {
    "axios": "axios-m01-JoinUrlPath",
    "cJSON": "cJSON-m01-json_number_valid",
    "click": "click-m01-shell_quote",
    "express": "express-m02-EscapeRegex",
    "flask": "flask-m01-parse_qvalue",
    "jq": "jq-m02-glob_match",
    "json-c": "json-c-m02-pointer_unescape",
    "requests": "requests-m02-auth_origin",
    "ripgrep": "ripgrep-m01-parse_binary_size",
    "serde": "serde-m04-common_char_prefix",
}
env = dict(os.environ, UI_CHAT_RETRIES="4", UI_CHAT_TIMEOUT_MS="300000")
for repo, task in CASES.items():
    repo_json = INPUT / (repo + ".repos.json")
    cmd = [
        "/usr/bin/python3", str(BENCH),
        "--repos", str(repo_json),
        "--tasks", str(INPUT / (repo + ".tasks.json")),
        "--ui", UI, "--only", repo, "--task", task,
        "--provider-cmd", "/mnt/x/dsh_ws/ui-research/tools/research/gpt6_provider.sh",
        "--model-label", "GPT-6-Astra (relay, subset)",
        "--attempts", "1", "--timeout", "900",
        "--out", str(OUT / repo),
    ]
    print("SUBSET", repo, task, flush=True)
    subprocess.run(cmd, env=env, check=False)
