#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'flask-m01-parse_qvalue'
TARGET = 'src/flask/helpers.py'
NAME = 'ui_rc_parse_qvalue'
LANG = 'python'
START = '# UI_RC_BENCH:flask-m01-parse_qvalue:START'
END = '# UI_RC_BENCH:flask-m01-parse_qvalue:END'
SIGNATURE = 'def ui_rc_parse_qvalue(value: str) -> float | None:'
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
tests = 'assert ui_rc_parse_qvalue("0") == 0.0\nassert ui_rc_parse_qvalue("1.000") == 1.0\nassert ui_rc_parse_qvalue(".5") == 0.5\nassert ui_rc_parse_qvalue("0.125") == 0.125\nassert ui_rc_parse_qvalue("1.001") is None\nassert ui_rc_parse_qvalue(".1234") is None\nassert ui_rc_parse_qvalue("+0.5") is None\nassert ui_rc_parse_qvalue("1e-1") is None\nassert ui_rc_parse_qvalue(".") is None'
exec(tests, globals())
print("PASS " + TASK)
