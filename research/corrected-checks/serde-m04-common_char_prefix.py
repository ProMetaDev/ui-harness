#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'serde-m04-common_char_prefix'
TARGET = 'serde_core/src/lib.rs'
NAME = 'ui_rc_common_char_prefix'
LANG = 'rust'
START = '// UI_RC_BENCH:serde-m04-common_char_prefix:START'
END = '// UI_RC_BENCH:serde-m04-common_char_prefix:END'
SIGNATURE = 'pub fn ui_rc_common_char_prefix(left: &str, right: &str) -> usize'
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
source = block + "\nfn main() {\n" + 'assert_eq!(ui_rc_common_char_prefix("é中x", "é外y"), 1);\nassert_eq!(ui_rc_common_char_prefix("abc", "abc"), 3);\nassert_eq!(ui_rc_common_char_prefix("", "x"), 0);' + "\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-rust-") as tmp:
    src = Path(tmp) / "check.rs"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["rustc", "--edition=2021", "-Awarnings", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
