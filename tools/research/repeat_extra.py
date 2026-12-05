#!/usr/bin/env python3
"""Extra runs 4-5 for the two code-flaky tasks."""
import json
import shutil
import subprocess
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
EV = ROOT / "out/bench/rc-0.3.1-edit-recovery-r2-modify"
TASKS = ROOT / "out/bench/tasks-final"
REPOS = ROOT / "out/bench-repos"
OUT = ROOT / "out/bench/research-repeats-extra"
UI = "/home/fairy/ui-release040-target/release/ui"
BENCH = "/mnt/x/dsh_ws/ui-release-v040/tools/bench_repos.py"
NODE = "/home/fairy/.nvm/versions/node/v22.23.3/bin/node"
CHAT = "/mnt/x/dsh_ws/harness-v2/tools/chat_compat.mjs"
CASES = [
    ("express", "express-m04-ParseTrustProxy"),
    ("requests", "requests-m01-unquote_header_filename"),
]
meta = {r["name"]: r for r in json.loads((EV / "repos.json").read_text(encoding="utf-8"))}
OUT.mkdir(parents=True, exist_ok=True)
for repo, task_id in CASES:
    m = meta[repo]
    ws = REPOS / repo
    for run in (4, 5):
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
        if report.is_file():
            d = json.loads(report.read_text(encoding="utf-8"))
            t = d["repos"][0]["tasks"][0]
            r = t.get("run") or {}
            print("DONE", task_id, run, t.get("status"), (t.get("taskVerify") or {}).get("rc"),
                  r.get("reason"), t.get("changedCount"), flush=True)
        else:
            print("NO_REPORT", task_id, run, flush=True)
