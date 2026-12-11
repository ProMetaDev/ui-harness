#!/usr/bin/env python3
import json

p = "/home/fairy/ui-soak-v040d-state.json"
d = json.load(open(p, encoding="utf-8"))
if d.get("phase") == "running":
    d["phase"] = "interrupted"
    d["lastError"] = "paused by user"
    open(p, "w", encoding="utf-8").write(json.dumps(d, ensure_ascii=False, indent=2) + "\n")
print(d.get("phase"), d.get("rounds"), d.get("lastRound"), d.get("binary"))
