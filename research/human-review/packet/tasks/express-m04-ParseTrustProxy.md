# express-m04-ParseTrustProxy

- repo: express
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/express-m04-ParseTrustProxy.py
- stability: flipped
- final3: status=done tv=0 changed=1

## Prompt

在 lib/utils.js 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：function uiRcParseTrustProxy(value)
行为：接受布尔值并原样返回；接受 1..65535 的安全整数并原样返回；字符串按逗号分隔，去 ASCII 空白，单项若 /^[0-9]+$/ 且 1..65535 转 Number，否则转小写字符串；拒绝空项、越界数字、负号和其他类型返回 null。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:express-m04-ParseTrustProxy:START
// UI_RC_BENCH:express-m04-ParseTrustProxy:END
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
      "text": "// UI_RC_BENCH:express-m04-ParseTrustProxy:START"
    },
    {
      "path": "lib/utils.js",
      "text": "function uiRcParseTrustProxy(value)"
    }
  ],
  "answer_contains": [
    "uiRcParseTrustProxy"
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

```
