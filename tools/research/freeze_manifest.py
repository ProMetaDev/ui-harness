#!/usr/bin/env python3
"""Freeze task/check/repo/binary fingerprints for the repeat study."""
import hashlib
import json
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
EV = ROOT / "out/bench/rc-0.3.1-edit-recovery-r2-modify"
OUT = Path("/mnt/x/dsh_ws/ui-research/research/data")
BIN = Path("/home/fairy/ui-release040-target/release/ui")


def sha(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


tasks = []
for t in json.loads((EV / "tasks.json").read_text(encoding="utf-8")):
    if t.get("category") != "code-modification":
        continue
    verify = t.get("verify") or ""
    check = Path(verify.split()[-1]) if verify else None
    tasks.append({
        "id": t["id"],
        "repo": t["repo"],
        "prompt_sha256": hashlib.sha256(t["prompt"].encode("utf-8")).hexdigest(),
        "check": str(check) if check else "",
        "check_sha256": sha(check) if check and check.is_file() else "",
    })

repos = json.loads((EV / "repos.json").read_text(encoding="utf-8"))
manifest = {
    "schema": 1,
    "binary": {"path": str(BIN), "sha256": sha(BIN)},
    "tasks": tasks,
    "repos": [{"name": r["name"], "commit": r["commit"]} for r in repos],
    "source": str(EV),
}
(OUT / "repro-manifest.json").write_text(
    json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
print("binary", manifest["binary"])
print("tasks", len(tasks), "repos", len(repos))
