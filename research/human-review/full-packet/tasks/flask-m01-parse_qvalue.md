# flask-m01-parse_qvalue

- repo: flask
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/flask-m01-parse_qvalue.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 src/flask/helpers.py 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：def ui_rc_parse_qvalue(value: str) -> float | None:
行为：严格解析 HTTP qvalue：接受 0、1、0.5、.5、1.000 等形式，最多三位小数；拒绝空白、正负号、指数、空串、小数点后无数字及 >1；返回 float，非法返回 None。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
# UI_RC_BENCH:flask-m01-parse_qvalue:START
# UI_RC_BENCH:flask-m01-parse_qvalue:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "src/flask/helpers.py"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "src/flask/helpers.py",
      "text": "# UI_RC_BENCH:flask-m01-parse_qvalue:START"
    },
    {
      "path": "src/flask/helpers.py",
      "text": "def ui_rc_parse_qvalue(value: str) -> float | None:"
    }
  ],
  "answer_contains": [
    "ui_rc_parse_qvalue"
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

TASK = 'flask-m01-parse_qvalue'
TARGET = 'src/flask/helpers.py'
NAME = 'ui_rc_parse_qvalue'
LANG = 'python'
START = '# UI_RC_BENCH:flask-m01-parse_qvalue:START'
END = '# UI_RC_BENCH:flask-m01-parse_qvalue:END'
SIGNATURE = 'def ui_rc_parse_qvalue(value: str) -> float | None:'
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
tests = 'assert ui_rc_parse_qvalue("0") == 0.0\nassert ui_rc_parse_qvalue("1.000") == 1.0\nassert ui_rc_parse_qvalue(".5") == 0.5\nassert ui_rc_parse_qvalue("0.125") == 0.125\nassert ui_rc_parse_qvalue("1.001") is None\nassert ui_rc_parse_qvalue(".1234") is None\nassert ui_rc_parse_qvalue("+0.5") is None\nassert ui_rc_parse_qvalue("1e-1") is None\nassert ui_rc_parse_qvalue(".") is None'
exec(tests, globals())
print("PASS " + TASK)

```
