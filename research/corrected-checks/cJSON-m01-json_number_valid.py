#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'cJSON-m01-json_number_valid'
TARGET = 'cJSON.c'
NAME = 'ui_rc_json_number_valid'
LANG = 'c'
START = '// UI_RC_BENCH:cJSON-m01-json_number_valid:START'
END = '// UI_RC_BENCH:cJSON-m01-json_number_valid:END'
SIGNATURE = 'int ui_rc_json_number_valid(const char *text)'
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
source = "#include <assert.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n" + '' + "\n" + block + "\nint main(void) {\n" + 'assert(ui_rc_json_number_valid("0"));\nassert(ui_rc_json_number_valid("-12.5e+2"));\nassert(ui_rc_json_number_valid("1E-3"));\nassert(!ui_rc_json_number_valid("00"));\nassert(!ui_rc_json_number_valid("01"));\nassert(!ui_rc_json_number_valid("1."));\nassert(!ui_rc_json_number_valid(".5"));\nassert(!ui_rc_json_number_valid("1e"));\nassert(!ui_rc_json_number_valid("NaN"));\nassert(!ui_rc_json_number_valid("1x"));' + "\nreturn 0;\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-c-") as tmp:
    src = Path(tmp) / "check.c"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
