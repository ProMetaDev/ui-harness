#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'json-c-m04-ascii_case_equal'
TARGET = 'json_object.c'
NAME = 'ui_rc_ascii_case_equal'
LANG = 'c'
START = '// UI_RC_BENCH:json-c-m04-ascii_case_equal:START'
END = '// UI_RC_BENCH:json-c-m04-ascii_case_equal:END'
SIGNATURE = 'int ui_rc_ascii_case_equal(const char *left, const char *right)'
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
source = "#include <assert.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n" + '' + "\n" + block + "\nint main(void) {\n" + 'assert(ui_rc_ascii_case_equal("Content-Type", "content-type"));\nassert(ui_rc_ascii_case_equal("", ""));\nassert(!ui_rc_ascii_case_equal("a", "ab"));\nassert(!ui_rc_ascii_case_equal(NULL, "a"));' + "\nreturn 0;\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-c-") as tmp:
    src = Path(tmp) / "check.c"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
