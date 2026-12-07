#!/usr/bin/env python3
"""Materialize one prompt+check file per task for manual validity review."""
import csv
import json
from pathlib import Path

ROOT = Path("/mnt/x/dsh_ws/harness-v2")
EV = ROOT / "out/bench/rc-0.3.1-edit-recovery-r2-modify"
OUT = Path("/mnt/x/dsh_ws/ui-research/research/audit_inputs")
OUT.mkdir(parents=True, exist_ok=True)

tasks = json.loads((EV / "tasks.json").read_text(encoding="utf-8"))
mods = [t for t in tasks if t.get("category") == "code-modification"]
# context: stability and final-run observations
ctx = {}
for r in csv.DictReader((Path("/mnt/x/dsh_ws/ui-research/research/data/task_table.csv")).open(encoding="utf-8")):
    ctx[r["task"]] = r

index = []
for t in mods:
    verify = t.get("verify") or ""
    check = Path(verify.split()[-1]) if verify else None
    src = check.read_text(encoding="utf-8", errors="replace") if check and check.is_file() else "(missing)"
    c = ctx.get(t["id"], {})
    md = [
        f"# {t['id']}",
        "",
        f"- repo: {t.get('repo')}",
        f"- category: {t.get('category')}",
        f"- check: {check}",
        f"- stability: {c.get('stability', 'unknown')}",
        f"- final3: status={c.get('final3_reason', '')} tv={c.get('final3_tv', '')} changed={c.get('final3_changed', '')}",
        "",
        "## Prompt",
        "",
        t.get("prompt", ""),
        "",
        "## Expect",
        "",
        "```json",
        json.dumps(t.get("expect") or {}, ensure_ascii=False, indent=2),
        "```",
        "",
        "## Check source",
        "",
        "```python",
        src,
        "```",
        "",
    ]
    name = t["id"] + ".md"
    (OUT / name).write_text("\n".join(md), encoding="utf-8")
    index.append({"task": t["id"], "repo": t.get("repo"), "file": name})

(OUT / "index.csv").write_text(
    "task,repo,file\n" + "\n".join(f"{r['task']},{r['repo']},{r['file']}" for r in index) + "\n",
    encoding="utf-8")
print("wrote", len(index), "files to", OUT)
