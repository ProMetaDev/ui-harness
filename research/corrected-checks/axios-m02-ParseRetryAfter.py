#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'axios-m02-ParseRetryAfter'
TARGET = 'lib/utils.js'
NAME = 'uiRcParseRetryAfter'
LANG = 'javascript'
START = '// UI_RC_BENCH:axios-m02-ParseRetryAfter:START'
END = '// UI_RC_BENCH:axios-m02-ParseRetryAfter:END'
SIGNATURE = 'function uiRcParseRetryAfter(value)'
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
source = "const assert = require('node:assert/strict');\n" + block + "\n" + 'assert.equal(uiRcParseRetryAfter("0"), 0);\nassert.equal(uiRcParseRetryAfter("120"), 120);\nassert.equal(uiRcParseRetryAfter("001"), 1);\nassert.equal(uiRcParseRetryAfter(""), null);\nassert.equal(uiRcParseRetryAfter(" 1"), null);\nassert.equal(uiRcParseRetryAfter("-1"), null);\nassert.equal(uiRcParseRetryAfter("1.5"), null);\nassert.equal(uiRcParseRetryAfter("9007199254740992"), null);'
import shutil
node = shutil.which("node") or "/home/fairy/.nvm/versions/node/v22.23.3/bin/node"
subprocess.run([node, "-e", source], check=True)
print("PASS " + TASK)
