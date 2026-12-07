#!/usr/bin/env python3
import json
from pathlib import Path

root = Path("/mnt/x/dsh_ws/harness-v2")
ev = root / "out/bench/rc-0.3.1-edit-recovery-r2-modify"
meta = json.loads((ev / "repos.json").read_text(encoding="utf-8"))
out = []
for r in meta:
    m = dict(r)
    m["path"] = str(root / "out/bench-repos" / r["name"])
    out.append(m)
p = Path("/home/fairy/gpt6-input/all-repos.json")
p.parent.mkdir(parents=True, exist_ok=True)
p.write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
print("wrote", p, len(out))
