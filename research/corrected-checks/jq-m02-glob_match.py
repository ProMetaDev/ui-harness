#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'jq-m02-glob_match'
TARGET = 'src/util.c'
NAME = 'ui_rc_glob_match'
LANG = 'c'
START = '// UI_RC_BENCH:jq-m02-glob_match:START'
END = '// UI_RC_BENCH:jq-m02-glob_match:END'
SIGNATURE = 'int ui_rc_glob_match(const char *pattern, const char *text)'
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
source = "#include <assert.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n" + '' + "\n" + block + "\nint main(void) {\n" + 'assert(ui_rc_glob_match("*.c", "main.c"));\nassert(ui_rc_glob_match("a?c", "abc"));\nassert(!ui_rc_glob_match("a?c", "ac"));\nassert(ui_rc_glob_match("**", "xy"));\nassert(!ui_rc_glob_match("A*", "abc"));\nassert(!ui_rc_glob_match(NULL, "x"));' + "\nreturn 0;\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-c-") as tmp:
    src = Path(tmp) / "check.c"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
