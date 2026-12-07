#!/usr/bin/env python3
import ast
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TASK = 'express-m04-ParseTrustProxy'
TARGET = 'lib/utils.js'
NAME = 'uiRcParseTrustProxy'
LANG = 'javascript'
START = '// UI_RC_BENCH:express-m04-ParseTrustProxy:START'
END = '// UI_RC_BENCH:express-m04-ParseTrustProxy:END'
SIGNATURE = 'function uiRcParseTrustProxy(value)'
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
source = "const assert = require('node:assert/strict');\n" + block + "\n" + 'assert.equal(uiRcParseTrustProxy(true), true);\nassert.equal(uiRcParseTrustProxy(2), 2);\nassert.deepEqual(uiRcParseTrustProxy("loopback, 1, Link-Local"), ["loopback", 1, "link-local"]);\nassert.equal(uiRcParseTrustProxy("loopback,,proxy"), null);\nassert.equal(uiRcParseTrustProxy("0"), null);\nassert.equal(uiRcParseTrustProxy("65536"), null);\nassert.equal(uiRcParseTrustProxy("-1"), null);\nassert.equal(uiRcParseTrustProxy({}), null);'
import shutil
node = shutil.which("node") or "/home/fairy/.nvm/versions/node/v22.23.3/bin/node"
subprocess.run([node, "-e", source], check=True)
print("PASS " + TASK)
