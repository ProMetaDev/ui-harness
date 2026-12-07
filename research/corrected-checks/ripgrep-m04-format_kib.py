#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'ripgrep-m04-format_kib'
TARGET = 'crates/cli/src/human.rs'
NAME = 'ui_rc_format_kib'
LANG = 'rust'
START = '// UI_RC_BENCH:ripgrep-m04-format_kib:START'
END = '// UI_RC_BENCH:ripgrep-m04-format_kib:END'
SIGNATURE = 'pub fn ui_rc_format_kib(bytes: u64) -> String'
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
source = block + "\nfn main() {\n" + 'assert_eq!(ui_rc_format_kib(0), "0 B");\nassert_eq!(ui_rc_format_kib(1023), "1023 B");\nassert_eq!(ui_rc_format_kib(1024), "1.0 KiB");\nassert_eq!(ui_rc_format_kib(1536), "1.5 KiB");\nassert_eq!(ui_rc_format_kib(1048576), "1024.0 KiB");' + "\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-rust-") as tmp:
    src = Path(tmp) / "check.rs"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["rustc", "--edition=2021", "-Awarnings", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)
