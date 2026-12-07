#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'ripgrep-m02-simple_glob_match'
TARGET = 'crates/globset/src/glob.rs'
NAME = 'ui_rc_simple_glob_match'
LANG = 'rust'
START = '// UI_RC_BENCH:ripgrep-m02-simple_glob_match:START'
END = '// UI_RC_BENCH:ripgrep-m02-simple_glob_match:END'
SIGNATURE = 'pub fn ui_rc_simple_glob_match(pattern: &str, text: &str) -> bool'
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
source = block + "\nfn main() {\n" + 'assert!(ui_rc_simple_glob_match("*.rs", "main.rs"));\nassert!(ui_rc_simple_glob_match("a?c", "abc"));\nassert!(!ui_rc_simple_glob_match("a?c", "ac"));\nassert!(ui_rc_simple_glob_match("**", "é"));\nassert!(!ui_rc_simple_glob_match("A*", "abc"));' + "\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-rust-") as tmp:
    src = Path(tmp) / "check.rs"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["rustc", "--edition=2021", "-Awarnings", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
