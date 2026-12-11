# click-m02-wrap_plain

- repo: click
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/click-m02-wrap_plain.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 src/click/_textwrap.py 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：def ui_rc_wrap_plain(text: str, width: int) -> list[str]:
行为：把连续 ASCII 空白折叠为单词分隔符，按贪心策略包装；width<=0 返回 []；空文本返回 []；单词长度超过 width 时仍独占一行，不拆词；行内单词用单个空格连接。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
# UI_RC_BENCH:click-m02-wrap_plain:START
# UI_RC_BENCH:click-m02-wrap_plain:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "src/click/_textwrap.py"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "src/click/_textwrap.py",
      "text": "# UI_RC_BENCH:click-m02-wrap_plain:START"
    },
    {
      "path": "src/click/_textwrap.py",
      "text": "def ui_rc_wrap_plain(text: str, width: int) -> list[str]:"
    }
  ],
  "answer_contains": [
    "ui_rc_wrap_plain"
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

TASK = 'click-m02-wrap_plain'
TARGET = 'src/click/_textwrap.py'
NAME = 'ui_rc_wrap_plain'
LANG = 'python'
START = '# UI_RC_BENCH:click-m02-wrap_plain:START'
END = '# UI_RC_BENCH:click-m02-wrap_plain:END'
SIGNATURE = 'def ui_rc_wrap_plain(text: str, width: int) -> list[str]:'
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
tests = 'assert ui_rc_wrap_plain("", 10) == []\nassert ui_rc_wrap_plain("a  b\\nc", 10) == ["a b c"]\nassert ui_rc_wrap_plain("aa bb cc", 5) == ["aa bb", "cc"]\nassert ui_rc_wrap_plain("abcdef gh", 3) == ["abcdef", "gh"]\nassert ui_rc_wrap_plain("a b", 0) == []'
exec(tests, globals())
print("PASS " + TASK)

```
