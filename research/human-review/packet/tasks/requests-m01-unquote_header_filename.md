# requests-m01-unquote_header_filename

- repo: requests
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/requests-m01-unquote_header_filename.py
- stability: flipped
- final3: status=done tv=0 changed=1

## Prompt

在 src/requests/utils.py 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：def ui_rc_unquote_header_filename(value: str) -> str | None:
行为：解析 Content-Disposition 风格文件名：若含 filename*=UTF-8'' 前缀则对其余部分做严格 UTF-8 percent 解码；否则若两端都是双引号则去掉引号并把 \" 与 \\ 还原；空结果、无文件名参数或非法 percent/UTF-8 返回 None；普通未加引号 filename=name 也接受。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
# UI_RC_BENCH:requests-m01-unquote_header_filename:START
# UI_RC_BENCH:requests-m01-unquote_header_filename:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "src/requests/utils.py"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "src/requests/utils.py",
      "text": "# UI_RC_BENCH:requests-m01-unquote_header_filename:START"
    },
    {
      "path": "src/requests/utils.py",
      "text": "def ui_rc_unquote_header_filename(value: str) -> str | None:"
    }
  ],
  "answer_contains": [
    "ui_rc_unquote_header_filename"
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

TASK = 'requests-m01-unquote_header_filename'
TARGET = 'src/requests/utils.py'
NAME = 'ui_rc_unquote_header_filename'
LANG = 'python'
START = '# UI_RC_BENCH:requests-m01-unquote_header_filename:START'
END = '# UI_RC_BENCH:requests-m01-unquote_header_filename:END'
SIGNATURE = 'def ui_rc_unquote_header_filename(value: str) -> str | None:'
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
tests = 'assert ui_rc_unquote_header_filename("filename=plain.txt") == "plain.txt"\nassert ui_rc_unquote_header_filename(\'filename="a b.txt"\') == "a b.txt"\nassert ui_rc_unquote_header_filename("filename*=UTF-8\'\'caf%C3%A9.txt") == "café.txt"\nassert ui_rc_unquote_header_filename("filename*=UTF-8\'\'bad%ZZ") is None\nassert ui_rc_unquote_header_filename("filename*=UTF-8\'\'%FF") is None\nassert ui_rc_unquote_header_filename("name=x") is None\nassert ui_rc_unquote_header_filename("filename=") is None'
exec(tests, globals())
print("PASS " + TASK)

```
