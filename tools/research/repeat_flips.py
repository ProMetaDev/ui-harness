#!/usr/bin/env python3
"""Run the 5 flipped tasks 3x each with the frozen 0.4.0 binary/task set."""
import csv
import json
import shutil
import subprocess
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
EV = ROOT / "out/bench/rc-0.3.1-edit-recovery-r2-modify"
TASKS = ROOT / "out/bench/tasks-final"
REPOS = ROOT / "out/bench-repos"
OUT = ROOT / "out/bench/research-repeats"
UI = "/home/fairy/ui-release040-target/release/ui"
BENCH = "/mnt/x/dsh_ws/ui-release-v040/tools/bench_repos.py"
NODE = "/home/fairy/.nvm/versions/node/v22.23.3/bin/node"
CHAT = "/mnt/x/dsh_ws/harness-v2/tools/chat_compat.mjs"

CASES = [
    ("express", "express-m04-ParseTrustProxy"),
    ("requests", "requests-m01-unquote_header_filename"),
    ("ripgrep", "ripgrep-m01-parse_binary_size"),
    ("serde", "serde-m02-json_escape"),
    ("serde", "serde-m04-common_char_prefix"),
]
REPEATS = 3
meta = {r["name"]: r for r in json.loads((EV / "repos.json").read_text(encoding="utf-8"))}
OUT.mkdir(parents=True, exist_ok=True)
rows = []

for repo, task_id in CASES:
    m = meta[repo]
    ws = REPOS / repo
    for run in range(1, REPEATS + 1):
        subprocess.run(["git", "-C", str(ws), "reset", "--hard", m["commit"]], check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        subprocess.run(["git", "-C", str(ws), "clean", "-fdq"], check=False,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        shutil.rmtree(ws / ".ui", ignore_errors=True)
        run_dir = OUT / "runs" / repo / task_id / ("run%d" % run)
        if run_dir.exists():
            shutil.rmtree(run_dir)
        repos_json = OUT / "inputs" / repo / (task_id + ".repos.json")
        repos_json.parent.mkdir(parents=True, exist_ok=True)
        repos_json.write_text(json.dumps([{**m, "path": str(ws)}], ensure_ascii=False),
                              encoding="utf-8")
        cmd = [
            "/usr/bin/python3", BENCH,
            "--repos", str(repos_json),
            "--tasks", str(TASKS / (repo + ".json")),
            "--ui", UI,
            "--only", repo, "--task", task_id,
            "--provider-cmd", f"{NODE} {CHAT}",
            "--attempts", "1", "--timeout", "900",
            "--out", str(run_dir),
        ]
        print("START", task_id, "run", run, flush=True)
        subprocess.run(cmd, check=False)
        report = run_dir / "report.json"
        rec = {"task": task_id, "repo": repo, "run": run, "status": "no_report"}
        if report.is_file():
            d = json.loads(report.read_text(encoding="utf-8"))
            t = d["repos"][0]["tasks"][0]
            runinfo = t.get("run") or {}
            rec = {
                "task": task_id, "repo": repo, "run": run,
                "status": t.get("status"),
                "taskVerify": (t.get("taskVerify") or {}).get("rc"),
                "reason": runinfo.get("reason"),
                "changed": t.get("changedCount"),
                "tokens": runinfo.get("tokens"),
                "calls": runinfo.get("toolCalls"),
                "checks": "|".join(c["check"] for c in (t.get("expect") or {}).get("checks", [])
                                   if not c.get("passed")),
            }
        rows.append(rec)
        print("DONE", rec, flush=True)
        with (OUT / "repeats.csv").open("w", newline="", encoding="utf-8") as f:
            w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
            w.writeheader()
            w.writerows(rows)

print("ALL DONE", flush=True)
