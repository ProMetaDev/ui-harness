# requests-m02-auth_origin

- repo: requests
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/requests-m02-auth_origin.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 src/requests/models.py 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：def ui_rc_auth_origin(url: str) -> tuple[str, str, int | None] | None:
行为：仅解析 http/https URL，返回 (小写 scheme, 小写 hostname, 显式端口或默认端口)；拒绝缺失 hostname、非法端口、URL 中含 userinfo 与其他 scheme；路径和查询不影响 origin。使用 urllib.parse，不联网。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
# UI_RC_BENCH:requests-m02-auth_origin:START
# UI_RC_BENCH:requests-m02-auth_origin:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "src/requests/models.py"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "src/requests/models.py",
      "text": "# UI_RC_BENCH:requests-m02-auth_origin:START"
    },
    {
      "path": "src/requests/models.py",
      "text": "def ui_rc_auth_origin(url: str) -> tuple[str, str, int | None] | None:"
    }
  ],
  "answer_contains": [
    "ui_rc_auth_origin"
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

TASK = 'requests-m02-auth_origin'
TARGET = 'src/requests/models.py'
NAME = 'ui_rc_auth_origin'
LANG = 'python'
START = '# UI_RC_BENCH:requests-m02-auth_origin:START'
END = '# UI_RC_BENCH:requests-m02-auth_origin:END'
SIGNATURE = 'def ui_rc_auth_origin(url: str) -> tuple[str, str, int | None] | None:'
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
tree = ast.parse(block)
fn = next((n for n in tree.body if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef)) and n.name == NAME), None)
if fn is None:
    raise SystemExit("function not found")
module = ast.Module(body=[fn], type_ignores=[])
ast.fix_missing_locations(module)
namespace = {}
exec(compile(module, TARGET, "exec"), namespace)
fn = namespace[NAME]
globals()[NAME] = fn
tests = 'assert ui_rc_auth_origin("HTTP://Example.COM/a") == ("http", "example.com", 80)\nassert ui_rc_auth_origin("https://example.com:443/x") == ("https", "example.com", 443)\nassert ui_rc_auth_origin("http://example.com:8080") == ("http", "example.com", 8080)\nassert ui_rc_auth_origin("ftp://example.com") is None\nassert ui_rc_auth_origin("http://user@example.com") is None\nassert ui_rc_auth_origin("http://example.com:bad") is None'
exec(tests, globals())
print("PASS " + TASK)

```
