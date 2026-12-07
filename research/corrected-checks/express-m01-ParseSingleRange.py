#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'express-m01-ParseSingleRange'
TARGET = 'lib/utils.js'
NAME = 'uiRcParseSingleRange'
LANG = 'javascript'
START = '// UI_RC_BENCH:express-m01-ParseSingleRange:START'
END = '// UI_RC_BENCH:express-m01-ParseSingleRange:END'
SIGNATURE = 'function uiRcParseSingleRange(value)'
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
source = "const assert = require('node:assert/strict');\n" + block + "\n" + 'assert.deepEqual(uiRcParseSingleRange("bytes=0-99"), {start: 0, end: 99});\nassert.deepEqual(uiRcParseSingleRange("bytes=-500"), {suffix: 500});\nassert.equal(uiRcParseSingleRange("bytes=5-4"), null);\nassert.equal(uiRcParseSingleRange("bytes=-0"), null);\nassert.equal(uiRcParseSingleRange("bytes=0-1,3-4"), null);\nassert.equal(uiRcParseSingleRange(" bytes=0-1"), null);'
import shutil
node = shutil.which("node") or "/home/fairy/.nvm/versions/node/v22.23.3/bin/node"
subprocess.run([node, "-e", source], check=True)
print("PASS " + TASK)
