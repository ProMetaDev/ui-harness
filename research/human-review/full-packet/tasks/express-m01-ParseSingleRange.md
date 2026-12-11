# express-m01-ParseSingleRange

- repo: express
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/express-m01-ParseSingleRange.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 lib/utils.js 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：function uiRcParseSingleRange(value)
行为：只解析单个 bytes=start-end 或 bytes=-suffix；start/end/suffix 为非负 ASCII 十进制整数，start<=end，suffix>=1；拒绝多范围、空白、负号、其他单位和 end<start；返回 {start,end} 或 {suffix}，非法返回 null。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:express-m01-ParseSingleRange:START
// UI_RC_BENCH:express-m01-ParseSingleRange:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "lib/utils.js"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "lib/utils.js",
      "text": "// UI_RC_BENCH:express-m01-ParseSingleRange:START"
    },
    {
      "path": "lib/utils.js",
      "text": "function uiRcParseSingleRange(value)"
    }
  ],
  "answer_contains": [
    "uiRcParseSingleRange"
  ],
  "answer_min_chars": 80
}
```

## Check source

```python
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

```
