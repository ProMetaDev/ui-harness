#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'requests-m01-unquote_header_filename'
TARGET = 'src/requests/utils.py'
NAME = 'ui_rc_unquote_header_filename'
LANG = 'python'
START = '# UI_RC_BENCH:requests-m01-unquote_header_filename:START'
END = '# UI_RC_BENCH:requests-m01-unquote_header_filename:END'
SIGNATURE = 'def ui_rc_unquote_header_filename(value: str) -> str | None:'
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
tests = 'assert ui_rc_unquote_header_filename("filename=plain.txt") == "plain.txt"\nassert ui_rc_unquote_header_filename(\'filename="a b.txt"\') == "a b.txt"\nassert ui_rc_unquote_header_filename("filename*=UTF-8\'\'caf%C3%A9.txt") == "café.txt"\nassert ui_rc_unquote_header_filename("filename*=UTF-8\'\'bad%ZZ") is None\nassert ui_rc_unquote_header_filename("filename*=UTF-8\'\'%FF") is None\nassert ui_rc_unquote_header_filename("name=x") is None\nassert ui_rc_unquote_header_filename("filename=") is None'
exec(tests, globals())
print("PASS " + TASK)
