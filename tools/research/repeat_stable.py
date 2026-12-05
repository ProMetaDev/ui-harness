#!/usr/bin/env python3
"""Run 10 stable tasks 3x each to estimate baseline variance."""
import json
import shutil
import subprocess
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
EV = ROOT / "out/bench/rc-0.3.1-edit-recovery-r2-modify"
TASKS = ROOT / "out/bench/tasks-final"
REPOS = ROOT / "out/bench-repos"
OUT = ROOT / "out/bench/research-repeats-stable"
UI = "/home/fairy/ui-release040-target/release/ui"
BENCH = "/mnt/x/dsh_ws/ui-release-v040/tools/bench_repos.py"
NODE = "/home/fairy/.nvm/versions/node/v22.23.3/bin/node"
CHAT = "/mnt/x/dsh_ws/harness-v2/tools/chat_compat.mjs"
CASES = [
    ("axios", "axios-m01-JoinUrlPath"),
    ("cJSON", "cJSON-m01-json_number_valid"),
    ("click", "click-m02-wrap_plain"),
    ("express", "express-m01-ParseSingleRange"),
    ("flask", "flask-m01-parse_qvalue"),
    ("jq", "jq-m02-glob_match"),
    ("json-c", "json-c-m02-pointer_unescape"),
    ("requests", "requests-m02-auth_origin"),
    ("ripgrep", "ripgrep-m02-simple_glob_match"),
    ("serde", "serde-m03-parse_decimal_u64"),
]
meta = {r["name"]: r for r in json.loads((EV / "repos.json").read_text(encoding="utf-8"))}
OUT.mkdir(parents=True, exist_ok=True)
rows = []
for repo, task_id in CASES:
    m = meta[repo]
    ws = REPOS / repo
    for run in (1, 2, 3):
        subprocess.run(["git", "-C", str(ws), "reset", "--hard", m["commit"]], check=True,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        subprocess.run(["git", "-C", str(ws), "clean", "-fdq"], check=False,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        shutil.rmtree(ws / ".ui", ignore_errors=True)
        run_dir = OUT / "runs" / repo / task_id / ("run%d" % run)
        if run_dir.exists():
            shutil.rmtree(run_dir)
        rj = OUT / "inputs" / repo / (task_id + ".repos.json")
        rj.parent.mkdir(parents=True, exist_ok=True)
        rj.write_text(json.dumps([{**m, "path": str(ws)}], ensure_ascii=False), encoding="utf-8")
        cmd = ["/usr/bin/python3", BENCH, "--repos", str(rj),
               "--tasks", str(TASKS / (repo + ".json")),
               "--ui", UI, "--only", repo, "--task", task_id,
               "--provider-cmd", f"{NODE} {CHAT}", "--attempts", "1", "--timeout", "900",
               "--out", str(run_dir)]
        print("START", task_id, run, flush=True)
        subprocess.run(cmd, check=False)
        report = run_dir / "report.json"
        rec = {"task": task_id, "repo": repo, "run": run, "status": "no_report"}
        if report.is_file():
            d = json.loads(report.read_text(encoding="utf-8"))
            t = d["repos"][0]["tasks"][0]
            r = t.get("run") or {}
            rec = {"task": task_id, "repo": repo, "run": run,
                   "status": t.get("status"),
                   "taskVerify": (t.get("taskVerify") or {}).get("rc"),
                   "reason": r.get("reason"), "changed": t.get("changedCount"),
                   "tokens": r.get("tokens"), "calls": r.get("toolCalls")}
        rows.append(rec)
        print("DONE", rec, flush=True)
        with (OUT / "stable.csv").open("w", newline="", encoding="utf-8") as f:
            import csv
            w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
            w.writeheader(); w.writerows(rows)
print("ALL DONE", flush=True)
