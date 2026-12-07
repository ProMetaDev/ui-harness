#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'jq-m03-utf8_valid'
TARGET = 'src/util.c'
NAME = 'ui_rc_utf8_valid'
LANG = 'c'
START = '// UI_RC_BENCH:jq-m03-utf8_valid:START'
END = '// UI_RC_BENCH:jq-m03-utf8_valid:END'
SIGNATURE = 'int ui_rc_utf8_valid(const unsigned char *s, size_t len)'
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
source = "#include <assert.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n" + '#include <stddef.h>' + "\n" + block + "\nint main(void) {\n" + 'const unsigned char good[] = {0x41, 0xC3, 0xA9, 0xF0, 0x90, 0x80, 0x80, 0};\nconst unsigned char overlong[] = {0xC0, 0x80};\nconst unsigned char surrogate[] = {0xED, 0xA0, 0x80};\nconst unsigned char high[] = {0xF4, 0x90, 0x80, 0x80};\nconst unsigned char trunc[] = {0xE2, 0x82};\nassert(ui_rc_utf8_valid(good, sizeof(good)));\nassert(!ui_rc_utf8_valid(overlong, sizeof(overlong)));\nassert(!ui_rc_utf8_valid(surrogate, sizeof(surrogate)));\nassert(!ui_rc_utf8_valid(high, sizeof(high)));\nassert(!ui_rc_utf8_valid(trunc, sizeof(trunc)));' + "\nreturn 0;\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-c-") as tmp:
    src = Path(tmp) / "check.c"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
