#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'jq-m01-parse_i64_decimal'
TARGET = 'src/util.c'
NAME = 'ui_rc_parse_i64_decimal'
LANG = 'c'
START = '// UI_RC_BENCH:jq-m01-parse_i64_decimal:START'
END = '// UI_RC_BENCH:jq-m01-parse_i64_decimal:END'
SIGNATURE = 'int ui_rc_parse_i64_decimal(const char *text, int64_t *out)'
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
source = "#include <assert.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n" + '#include <stdint.h>' + "\n" + block + "\nint main(void) {\n" + 'int64_t value = 0;\nassert(ui_rc_parse_i64_decimal("00042", &value) && value == 42);\nassert(ui_rc_parse_i64_decimal("-42", &value) && value == -42);\nassert(ui_rc_parse_i64_decimal("9223372036854775807", &value) && value == INT64_MAX);\nassert(ui_rc_parse_i64_decimal("-9223372036854775808", &value) && value == INT64_MIN);\nassert(!ui_rc_parse_i64_decimal("9223372036854775808", &value));\nassert(!ui_rc_parse_i64_decimal("+1", &value));\nassert(!ui_rc_parse_i64_decimal(" 1", &value));\nassert(!ui_rc_parse_i64_decimal("", &value));' + "\nreturn 0;\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-c-") as tmp:
    src = Path(tmp) / "check.c"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
