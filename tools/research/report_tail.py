#!/usr/bin/env python3
import json
import sys

d = json.load(open(sys.argv[1], encoding="utf-8"))
for repo in d.get("repos", []):
    for t in repo.get("tasks", []):
        if t.get("status") != "success":
            r = t.get("run") or {}
            print("TASK", t.get("id"), "reason", r.get("reason"), "tokens", r.get("tokens"))
            print((r.get("stderrTail") or "")[-1200:])
