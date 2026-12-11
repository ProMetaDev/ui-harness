# requests-m03-redirect_seen

- repo: requests
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/requests-m03-redirect_seen.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 src/requests/sessions.py 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：def ui_rc_redirect_seen(history: list[str], target: str) -> bool:
行为：判断 target 是否已按完整 URL 字符串精确出现在重定向历史中；保持列表顺序，不修改输入，不规范化 URL。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
# UI_RC_BENCH:requests-m03-redirect_seen:START
# UI_RC_BENCH:requests-m03-redirect_seen:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "src/requests/sessions.py"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "src/requests/sessions.py",
      "text": "# UI_RC_BENCH:requests-m03-redirect_seen:START"
    },
    {
      "path": "src/requests/sessions.py",
      "text": "def ui_rc_redirect_seen(history: list[str], target: str) -> bool:"
    }
  ],
  "answer_contains": [
    "ui_rc_redirect_seen"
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

TASK = 'requests-m03-redirect_seen'
TARGET = 'src/requests/sessions.py'
NAME = 'ui_rc_redirect_seen'
LANG = 'python'
START = '# UI_RC_BENCH:requests-m03-redirect_seen:START'
END = '# UI_RC_BENCH:requests-m03-redirect_seen:END'
SIGNATURE = 'def ui_rc_redirect_seen(history: list[str], target: str) -> bool:'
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
tests = 'assert ui_rc_redirect_seen([], "http://a") is False\nassert ui_rc_redirect_seen(["http://a", "http://b"], "http://b") is True\nassert ui_rc_redirect_seen(["HTTP://a"], "http://a") is False\nhistory = ["http://a"]\nassert ui_rc_redirect_seen(history, "http://b") is False and history == ["http://a"]'
exec(tests, globals())
print("PASS " + TASK)

```
