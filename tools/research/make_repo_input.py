#!/usr/bin/env python3
import json
import sys
from pathlib import Path

repo, task, out = sys.argv[1], sys.argv[2], Path(sys.argv[3])
root = Path("/mnt/x/dsh_ws/harness-v2")
ev = root / "out/bench/rc-0.3.1-edit-recovery-r2-modify"
meta = {r["name"]: r for r in json.loads((ev / "repos.json").read_text(encoding="utf-8"))}
m = dict(meta[repo])
m["path"] = str(root / "out/bench-repos" / repo)
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(json.dumps([m], ensure_ascii=False), encoding="utf-8")
print(out, m["path"], m["commit"])
