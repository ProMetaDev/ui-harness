#!/usr/bin/env python3
"""Build the corrected v2 task/check set from tasks-final.

Fixes:
- click-m01 empty-string prompt -> ''
- Python checks keep the whole block (imports/helpers), not only FunctionDef
- flask-m03 check requires XOR in a loop (constant-time requirement)
- serde-m01 prompt forbids cfg/feature gating and requires bare rustc
- express-m04 prompt disambiguates -1
"""
import json
import shutil
from pathlib import Path

SRC = Path("/mnt/x/dsh_ws/harness-v2/out/bench/tasks-final")
OUT = Path("/mnt/x/dsh_ws/ui-research/research/corrected-tasks")
CHECKS = Path("/mnt/x/dsh_ws/ui-research/research/corrected-checks")
OUT.mkdir(parents=True, exist_ok=True)
CHECKS.mkdir(parents=True, exist_ok=True)

PYTHON_TASKS = {"click", "flask", "requests"}
manifest = {"fixes": [], "tasks": []}

for src in sorted(SRC.glob("*.json")):
    tasks = [t for t in json.loads(src.read_text(encoding="utf-8"))
             if t.get("category") == "code-modification"]
    out_tasks = []
    for t in tasks:
        t = json.loads(json.dumps(t))
        tid = t["id"]
        repo = t["repo"]
        if tid == "click-m01-shell_quote":
            t["prompt"] = t["prompt"].replace('空串返回 ""', '空串返回 "\'\'"')
            manifest["fixes"].append(f"{tid}: empty-string prompt now matches check")
        if tid == "express-m04-ParseTrustProxy":
            t["prompt"] = t["prompt"].replace(
                "否则转小写字符串；拒绝空项、越界数字、负号和其他类型返回 null",
                "否则转小写字符串；但负号（包括 -1）必须先拒绝并返回 null，不得转小写；拒绝空项、越界数字、负号和其他类型返回 null")
            manifest["fixes"].append(f"{tid}: -1 ambiguity removed")
        if tid == "serde-m01-utf8_prefix":
            t["prompt"] += "\n实现不得使用 cfg/feature 门控；必须能在 bare rustc --edition=2021 下编译。"
            manifest["fixes"].append(f"{tid}: no cfg/feature gating")

        verify = t.get("verify") or ""
        src_check = Path(verify.split()[-1]) if verify else None
        if src_check and src_check.is_file():
            text = src_check.read_text(encoding="utf-8")
            if repo in PYTHON_TASKS:
                text = text.replace(
                    "module = ast.Module(body=[fn], type_ignores=[])",
                    "module = ast.Module(body=tree.body, type_ignores=[])")
                manifest["fixes"].append(f"{tid}: Python check keeps whole block")
            if tid == "flask-m03-constant_time_equal":
                text = text.replace(
                    "module = ast.Module(body=tree.body, type_ignores=[])",
                    "fn_node = fn\nmodule = ast.Module(body=tree.body, type_ignores=[])",
                    1)
                marker = "fn = namespace[NAME]\n"
                inject = marker + (
                    "_has_xor = any(isinstance(n, ast.BinOp) and isinstance(n.op, ast.BitXor) "
                    "for n in ast.walk(fn_node))\n"
                    "_has_loop = any(isinstance(n, (ast.For, ast.While)) for n in ast.walk(fn_node))\n"
                    "if not (_has_xor and _has_loop):\n"
                    "    raise SystemExit('constant-time check: expected XOR accumulation in a loop')\n")
                if marker not in text:
                    raise SystemExit("flask check marker not found: " + tid)
                text = text.replace(marker, inject, 1)
                manifest["fixes"].append(f"{tid}: check now requires XOR in a loop")
            dst = CHECKS / (tid + ".py")
            dst.write_text(text, encoding="utf-8")
            t["verify"] = f"python3 {dst}"
        out_tasks.append(t)
        manifest["tasks"].append({"id": tid, "repo": repo, "check": t.get("verify")})
    (OUT / (src.stem + ".json")).write_text(
        json.dumps(out_tasks, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

(OUT / "manifest.json").write_text(
    json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
print("tasks", len(manifest["tasks"]), "checks", len(list(CHECKS.glob("*.py"))))
