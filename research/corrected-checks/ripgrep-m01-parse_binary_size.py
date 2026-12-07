#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'ripgrep-m01-parse_binary_size'
TARGET = 'crates/cli/src/human.rs'
NAME = 'ui_rc_parse_binary_size'
LANG = 'rust'
START = '// UI_RC_BENCH:ripgrep-m01-parse_binary_size:START'
END = '// UI_RC_BENCH:ripgrep-m01-parse_binary_size:END'
SIGNATURE = 'pub fn ui_rc_parse_binary_size(value: &str) -> Option<u64>'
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
source = block + "\nfn main() {\n" + 'assert_eq!(ui_rc_parse_binary_size("0"), Some(0));\nassert_eq!(ui_rc_parse_binary_size("1KiB"), Some(1024));\nassert_eq!(ui_rc_parse_binary_size("2mib"), Some(2 * 1024 * 1024));\nassert_eq!(ui_rc_parse_binary_size("1GiB"), Some(1024 * 1024 * 1024));\nassert_eq!(ui_rc_parse_binary_size(" 1"), None);\nassert_eq!(ui_rc_parse_binary_size("1K"), None);\nassert_eq!(ui_rc_parse_binary_size("18446744073709551615B"), Some(u64::MAX));\nassert_eq!(ui_rc_parse_binary_size("18446744073709551615KiB"), None);' + "\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-rust-") as tmp:
    src = Path(tmp) / "check.rs"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["rustc", "--edition=2021", "-Awarnings", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
