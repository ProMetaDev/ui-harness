# flask-m03-constant_time_equal

- repo: flask
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/flask-m03-constant_time_equal.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 src/flask/sessions.py 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：def ui_rc_constant_time_equal(left: bytes, right: bytes) -> bool:
行为：比较两个 bytes 是否相等：先要求长度相同，再用逐字节 XOR 累加判断；不要使用短路逐元素比较；不同长度返回 False。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
# UI_RC_BENCH:flask-m03-constant_time_equal:START
# UI_RC_BENCH:flask-m03-constant_time_equal:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "src/flask/sessions.py"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "src/flask/sessions.py",
      "text": "# UI_RC_BENCH:flask-m03-constant_time_equal:START"
    },
    {
      "path": "src/flask/sessions.py",
      "text": "def ui_rc_constant_time_equal(left: bytes, right: bytes) -> bool:"
    }
  ],
  "answer_contains": [
    "ui_rc_constant_time_equal"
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

TASK = 'flask-m03-constant_time_equal'
TARGET = 'src/flask/sessions.py'
NAME = 'ui_rc_constant_time_equal'
LANG = 'python'
START = '# UI_RC_BENCH:flask-m03-constant_time_equal:START'
END = '# UI_RC_BENCH:flask-m03-constant_time_equal:END'
SIGNATURE = 'def ui_rc_constant_time_equal(left: bytes, right: bytes) -> bool:'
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
tests = 'assert ui_rc_constant_time_equal(b"", b"")\nassert ui_rc_constant_time_equal(b"abc", b"abc")\nassert not ui_rc_constant_time_equal(b"abc", b"abd")\nassert not ui_rc_constant_time_equal(b"a", b"aa")'
exec(tests, globals())
print("PASS " + TASK)

```
