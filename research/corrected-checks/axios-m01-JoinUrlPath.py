#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'axios-m01-JoinUrlPath'
TARGET = 'lib/utils.js'
NAME = 'uiRcJoinUrlPath'
LANG = 'javascript'
START = '// UI_RC_BENCH:axios-m01-JoinUrlPath:START'
END = '// UI_RC_BENCH:axios-m01-JoinUrlPath:END'
SIGNATURE = 'function uiRcJoinUrlPath(base, path)'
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
source = "const assert = require('node:assert/strict');\n" + block + "\n" + 'assert.equal(uiRcJoinUrlPath("http://a/", "/v1"), "http://a/v1");\nassert.equal(uiRcJoinUrlPath("http://a///", "///v1//"), "http://a/v1//");\nassert.equal(uiRcJoinUrlPath("", "/v1"), "v1");\nassert.equal(uiRcJoinUrlPath("http://a/", ""), "http://a");\nassert.equal(uiRcJoinUrlPath("", ""), "");'
import shutil
node = shutil.which("node") or "/home/fairy/.nvm/versions/node/v22.23.3/bin/node"
subprocess.run([node, "-e", source], check=True)
print("PASS " + TASK)
