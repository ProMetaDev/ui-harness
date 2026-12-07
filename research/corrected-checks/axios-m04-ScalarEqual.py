#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'axios-m04-ScalarEqual'
TARGET = 'lib/utils.js'
NAME = 'uiRcScalarEqual'
LANG = 'javascript'
START = '// UI_RC_BENCH:axios-m04-ScalarEqual:START'
END = '// UI_RC_BENCH:axios-m04-ScalarEqual:END'
SIGNATURE = 'function uiRcScalarEqual(left, right)'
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
source = "const assert = require('node:assert/strict');\n" + block + "\n" + 'assert.equal(uiRcScalarEqual(1, 1), true);\nassert.equal(uiRcScalarEqual(1, "1"), false);\nassert.equal(uiRcScalarEqual(NaN, NaN), true);\nassert.equal(uiRcScalarEqual(0, -0), true);\nassert.equal(uiRcScalarEqual(null, null), true);\nconst object = {};\nassert.equal(uiRcScalarEqual(object, object), false);'
import shutil
node = shutil.which("node") or "/home/fairy/.nvm/versions/node/v22.23.3/bin/node"
subprocess.run([node, "-e", source], check=True)
print("PASS " + TASK)
