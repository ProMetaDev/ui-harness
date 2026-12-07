#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'json-c-m01-json_escape_into'
TARGET = 'json_object.c'
NAME = 'ui_rc_json_escape_into'
LANG = 'c'
START = '// UI_RC_BENCH:json-c-m01-json_escape_into:START'
END = '// UI_RC_BENCH:json-c-m01-json_escape_into:END'
SIGNATURE = 'int ui_rc_json_escape_into(const char *src, char *dst, size_t cap)'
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
source = "#include <assert.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n" + '#include <stddef.h>\n#include <string.h>\n#include <stdio.h>' + "\n" + block + "\nint main(void) {\n" + 'char out[64];\nassert(ui_rc_json_escape_into("a\\"b", out, sizeof(out)) && strcmp(out, "a\\\\\\"b") == 0);\nassert(ui_rc_json_escape_into("a\\\\b", out, sizeof(out)) && strcmp(out, "a\\\\\\\\b") == 0);\nassert(ui_rc_json_escape_into("\\n\\t", out, sizeof(out)) && strcmp(out, "\\\\n\\\\t") == 0);\nassert(ui_rc_json_escape_into("\\x01", out, sizeof(out)) && strcmp(out, "\\\\u0001") == 0);\nassert(!ui_rc_json_escape_into("abcd", out, 4));' + "\nreturn 0;\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-c-") as tmp:
    src = Path(tmp) / "check.c"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
