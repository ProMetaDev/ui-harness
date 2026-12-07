# axios-m03-NormalizeHeaderName

- repo: axios
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/axios-m03-NormalizeHeaderName.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 lib/utils.js 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：function uiRcNormalizeHeaderName(name)
行为：去掉首尾 ASCII 空白并转小写；若结果为空或含 ASCII 控制字符、非 ASCII 字符或冒号则返回 null；不得使用 trim 之外的 Unicode 空白扩张规则。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:axios-m03-NormalizeHeaderName:START
// UI_RC_BENCH:axios-m03-NormalizeHeaderName:END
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
      "text": "// UI_RC_BENCH:axios-m03-NormalizeHeaderName:START"
    },
    {
      "path": "lib/utils.js",
      "text": "function uiRcNormalizeHeaderName(name)"
    }
  ],
  "answer_contains": [
    "uiRcNormalizeHeaderName"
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

TASK = 'axios-m03-NormalizeHeaderName'
TARGET = 'lib/utils.js'
NAME = 'uiRcNormalizeHeaderName'
LANG = 'javascript'
START = '// UI_RC_BENCH:axios-m03-NormalizeHeaderName:START'
END = '// UI_RC_BENCH:axios-m03-NormalizeHeaderName:END'
SIGNATURE = 'function uiRcNormalizeHeaderName(name)'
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
source = "const assert = require('node:assert/strict');\n" + block + "\n" + 'assert.equal(uiRcNormalizeHeaderName("  X-Token\\t"), "x-token");\nassert.equal(uiRcNormalizeHeaderName("Content-Type"), "content-type");\nassert.equal(uiRcNormalizeHeaderName(""), null);\nassert.equal(uiRcNormalizeHeaderName("X:Y"), null);\nassert.equal(uiRcNormalizeHeaderName("X\\nY"), null);\nassert.equal(uiRcNormalizeHeaderName("Xé"), null);'
import shutil
node = shutil.which("node") or "/home/fairy/.nvm/versions/node/v22.23.3/bin/node"
subprocess.run([node, "-e", source], check=True)
print("PASS " + TASK)

```
