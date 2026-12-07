#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'ripgrep-m03-escape_literal'
TARGET = 'crates/cli/src/escape.rs'
NAME = 'ui_rc_escape_literal'
LANG = 'rust'
START = '// UI_RC_BENCH:ripgrep-m03-escape_literal:START'
END = '// UI_RC_BENCH:ripgrep-m03-escape_literal:END'
SIGNATURE = 'pub fn ui_rc_escape_literal(value: &str) -> String'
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
source = block + "\nfn main() {\n" + 'assert_eq!(ui_rc_escape_literal("a\\\\b"), "a\\\\\\\\b");\nassert_eq!(ui_rc_escape_literal("\\n\\r\\t"), "\\\\n\\\\r\\\\t");\nassert_eq!(ui_rc_escape_literal("\\u{0001}\\u{007f}"), "\\\\x01\\\\x7F");\nassert_eq!(ui_rc_escape_literal("é"), "é");' + "\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-rust-") as tmp:
    src = Path(tmp) / "check.rs"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["rustc", "--edition=2021", "-Awarnings", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
