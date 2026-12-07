#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'cJSON-m02-utf8_valid'
TARGET = 'cJSON.c'
NAME = 'ui_rc_utf8_valid'
LANG = 'c'
START = '// UI_RC_BENCH:cJSON-m02-utf8_valid:START'
END = '// UI_RC_BENCH:cJSON-m02-utf8_valid:END'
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
source = "#include <assert.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n" + '#include <stddef.h>' + "\n" + block + "\nint main(void) {\n" + 'const unsigned char good[] = {0x41, 0xC3, 0xA9, 0xF4, 0x8F, 0xBF, 0xBF, 0};\nconst unsigned char bad[] = {0xF5, 0x80, 0x80, 0x80};\nconst unsigned char trunc[] = {0xE2, 0x82};\nassert(ui_rc_utf8_valid(good, sizeof(good)));\nassert(ui_rc_utf8_valid(NULL, 0));\nassert(!ui_rc_utf8_valid(NULL, 1));\nassert(!ui_rc_utf8_valid(bad, sizeof(bad)));\nassert(!ui_rc_utf8_valid(trunc, sizeof(trunc)));' + "\nreturn 0;\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-c-") as tmp:
    src = Path(tmp) / "check.c"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
