#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'click-m03-parse_bounded_int'
TARGET = 'src/click/types.py'
NAME = 'ui_rc_parse_bounded_int'
LANG = 'python'
START = '# UI_RC_BENCH:click-m03-parse_bounded_int:START'
END = '# UI_RC_BENCH:click-m03-parse_bounded_int:END'
SIGNATURE = 'def ui_rc_parse_bounded_int(text: str, minimum: int, maximum: int) -> int | None:'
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
tests = 'assert ui_rc_parse_bounded_int("-2", -3, 2) == -2\nassert ui_rc_parse_bounded_int("003", 0, 5) == 3\nassert ui_rc_parse_bounded_int("+1", 0, 5) is None\nassert ui_rc_parse_bounded_int(" 1", 0, 5) is None\nassert ui_rc_parse_bounded_int("6", 0, 5) is None\nassert ui_rc_parse_bounded_int("-", 0, 5) is None\nassert ui_rc_parse_bounded_int("1", 2, 1) is None'
exec(tests, globals())
print("PASS " + TASK)
