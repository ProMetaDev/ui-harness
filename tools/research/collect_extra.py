import csv
import json
from pathlib import Path

root = Path("/mnt/x/dsh_ws/harness-v2/out/bench/research-repeats-extra/runs")
out = Path("/mnt/x/dsh_ws/ui-research/research/data/repeats_extra.csv")
rows = []
for report in sorted(root.glob("*/*/run*/report.json")):
    d = json.loads(report.read_text(encoding="utf-8"))
    t = d["repos"][0]["tasks"][0]
    r = t.get("run") or {}
    rows.append({
        "task": t["id"], "repo": d["repos"][0]["name"],
        "run": report.parent.name.replace("run", ""),
        "status": t.get("status"),
        "taskVerify": (t.get("taskVerify") or {}).get("rc"),
        "reason": r.get("reason"), "changed": t.get("changedCount"),
        "tokens": r.get("tokens"), "calls": r.get("toolCalls"),
        "checks": "|".join(c["check"] for c in (t.get("expect") or {}).get("checks", [])
                           if not c.get("passed")),
    })
with out.open("w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
    w.writeheader(); w.writerows(rows)
print("wrote", out)
for r in rows:
    print(r)
