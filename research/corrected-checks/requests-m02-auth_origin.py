#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'requests-m02-auth_origin'
TARGET = 'src/requests/models.py'
NAME = 'ui_rc_auth_origin'
LANG = 'python'
START = '# UI_RC_BENCH:requests-m02-auth_origin:START'
END = '# UI_RC_BENCH:requests-m02-auth_origin:END'
SIGNATURE = 'def ui_rc_auth_origin(url: str) -> tuple[str, str, int | None] | None:'
root = Path(os.environ.get("UI_RC_BENCH_ROOT", os.getcwd())).resolve()
path = root / TARGET
if not path.is_file():
    raise SystemExit("missing target: %s" % path)
text = path.read_text(encoding="utf-8")
if text.count(START) != 1 or text.count(END) != 1:
    raise SystemExit("expected exactly one START/END marker pair")
block = text.split(START, 1)[1].split(END, 1)[0].strip("\n")
if SIGNATURE not in block:
    raise SystemExit("required signature not found")
tree = ast.parse(block)
fn = next((n for n in tree.body if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef)) and n.name == NAME), None)
if fn is None:
    raise SystemExit("function not found")
module = ast.Module(body=tree.body, type_ignores=[])
ast.fix_missing_locations(module)
namespace = {}
exec(compile(module, TARGET, "exec"), namespace)
fn = namespace[NAME]
globals()[NAME] = fn
tests = 'assert ui_rc_auth_origin("HTTP://Example.COM/a") == ("http", "example.com", 80)\nassert ui_rc_auth_origin("https://example.com:443/x") == ("https", "example.com", 443)\nassert ui_rc_auth_origin("http://example.com:8080") == ("http", "example.com", 8080)\nassert ui_rc_auth_origin("ftp://example.com") is None\nassert ui_rc_auth_origin("http://user@example.com") is None\nassert ui_rc_auth_origin("http://example.com:bad") is None'
exec(tests, globals())
print("PASS " + TASK)
