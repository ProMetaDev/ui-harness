#!/usr/bin/env python3
import json
from pathlib import Path

root = Path("/mnt/x/dsh_ws/harness-v2")
src = root / "out/bench/tasks-final"
dst = Path("/home/fairy/gpt6-input")
dst.mkdir(parents=True, exist_ok=True)
for p in sorted(src.glob("*.json")):
    tasks = [t for t in json.loads(p.read_text(encoding="utf-8"))
             if t.get("category") == "code-modification"]
    out = dst / (p.stem + ".tasks.json")
    out.write_text(json.dumps(tasks, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(out, len(tasks))
