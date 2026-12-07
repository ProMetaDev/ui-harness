#!/usr/bin/env python3
import json
from pathlib import Path

src = Path("/mnt/x/dsh_ws/harness-v2/out/bench/tasks-final")
tasks = []
for p in sorted(src.glob("*.json")):
    tasks.extend(t for t in json.loads(p.read_text(encoding="utf-8"))
                 if t.get("category") == "code-modification")
out = Path("/home/fairy/gpt6-input/all-tasks.json")
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps(tasks, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
print("wrote", out, len(tasks))
