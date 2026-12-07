#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'click-m02-wrap_plain'
TARGET = 'src/click/_textwrap.py'
NAME = 'ui_rc_wrap_plain'
LANG = 'python'
START = '# UI_RC_BENCH:click-m02-wrap_plain:START'
END = '# UI_RC_BENCH:click-m02-wrap_plain:END'
SIGNATURE = 'def ui_rc_wrap_plain(text: str, width: int) -> list[str]:'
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
tests = 'assert ui_rc_wrap_plain("", 10) == []\nassert ui_rc_wrap_plain("a  b\\nc", 10) == ["a b c"]\nassert ui_rc_wrap_plain("aa bb cc", 5) == ["aa bb", "cc"]\nassert ui_rc_wrap_plain("abcdef gh", 3) == ["abcdef", "gh"]\nassert ui_rc_wrap_plain("a b", 0) == []'
exec(tests, globals())
print("PASS " + TASK)
