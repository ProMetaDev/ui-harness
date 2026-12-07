#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'flask-m03-constant_time_equal'
TARGET = 'src/flask/sessions.py'
NAME = 'ui_rc_constant_time_equal'
LANG = 'python'
START = '# UI_RC_BENCH:flask-m03-constant_time_equal:START'
END = '# UI_RC_BENCH:flask-m03-constant_time_equal:END'
SIGNATURE = 'def ui_rc_constant_time_equal(left: bytes, right: bytes) -> bool:'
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
fn_node = fn
module = ast.Module(body=tree.body, type_ignores=[])
ast.fix_missing_locations(module)
namespace = {}
exec(compile(module, TARGET, "exec"), namespace)
fn = namespace[NAME]
_has_xor = any(isinstance(n, ast.BinOp) and isinstance(n.op, ast.BitXor) for n in ast.walk(fn_node))
_has_loop = any(isinstance(n, (ast.For, ast.While)) for n in ast.walk(fn_node))
if not (_has_xor and _has_loop):
    raise SystemExit('constant-time check: expected XOR accumulation in a loop')
globals()[NAME] = fn
tests = 'assert ui_rc_constant_time_equal(b"", b"")\nassert ui_rc_constant_time_equal(b"abc", b"abc")\nassert not ui_rc_constant_time_equal(b"abc", b"abd")\nassert not ui_rc_constant_time_equal(b"a", b"aa")'
exec(tests, globals())
print("PASS " + TASK)

