# requests-m04-last_header_value

- repo: requests
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/requests-m04-last_header_value.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 src/requests/structures.py 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：def ui_rc_last_header_value(items: list[tuple[str, str]], name: str) -> str | None:
行为：在 (名称, 值) 列表中按 ASCII 不区分大小写查找最后匹配项并返回其值；无匹配返回 None；重复项不合并；不得修改列表。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
# UI_RC_BENCH:requests-m04-last_header_value:START
# UI_RC_BENCH:requests-m04-last_header_value:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "src/requests/structures.py"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "src/requests/structures.py",
      "text": "# UI_RC_BENCH:requests-m04-last_header_value:START"
    },
    {
      "path": "src/requests/structures.py",
      "text": "def ui_rc_last_header_value(items: list[tuple[str, str]], name: str) -> str | None:"
    }
  ],
  "answer_contains": [
    "ui_rc_last_header_value"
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

TASK = 'requests-m04-last_header_value'
TARGET = 'src/requests/structures.py'
NAME = 'ui_rc_last_header_value'
LANG = 'python'
START = '# UI_RC_BENCH:requests-m04-last_header_value:START'
END = '# UI_RC_BENCH:requests-m04-last_header_value:END'
SIGNATURE = 'def ui_rc_last_header_value(items: list[tuple[str, str]], name: str) -> str | None:'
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
tests = 'assert ui_rc_last_header_value([], "X-A") is None\nassert ui_rc_last_header_value([("X-A", "1"), ("x-a", "2")], "X-A") == "2"\nassert ui_rc_last_header_value([("X-A", "")], "x-a") == ""\nitems = [("A", "1")]\nui_rc_last_header_value(items, "a")\nassert items == [("A", "1")]'
exec(tests, globals())
print("PASS " + TASK)

```
