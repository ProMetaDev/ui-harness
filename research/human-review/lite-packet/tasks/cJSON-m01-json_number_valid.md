# cJSON-m01-json_number_valid

- repo: cJSON
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/cJSON-m01-json_number_valid.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 cJSON.c 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：int ui_rc_json_number_valid(const char *text)
行为：验证完整 JSON number 语法：可选 -；整数为 0 或非零数字后跟数字；可选 . 后至少一位数字；可选 e/E 后可选 +/- 再至少一位数字；拒绝 NULL、空串、前导零、尾随字符和 NaN/Infinity。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:cJSON-m01-json_number_valid:START
// UI_RC_BENCH:cJSON-m01-json_number_valid:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "cJSON.c"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "cJSON.c",
      "text": "// UI_RC_BENCH:cJSON-m01-json_number_valid:START"
    },
    {
      "path": "cJSON.c",
      "text": "int ui_rc_json_number_valid(const char *text)"
    }
  ],
  "answer_contains": [
    "ui_rc_json_number_valid"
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

TASK = 'cJSON-m01-json_number_valid'
TARGET = 'cJSON.c'
NAME = 'ui_rc_json_number_valid'
LANG = 'c'
START = '// UI_RC_BENCH:cJSON-m01-json_number_valid:START'
END = '// UI_RC_BENCH:cJSON-m01-json_number_valid:END'
SIGNATURE = 'int ui_rc_json_number_valid(const char *text)'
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
source = "#include <assert.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n" + '' + "\n" + block + "\nint main(void) {\n" + 'assert(ui_rc_json_number_valid("0"));\nassert(ui_rc_json_number_valid("-12.5e+2"));\nassert(ui_rc_json_number_valid("1E-3"));\nassert(!ui_rc_json_number_valid("00"));\nassert(!ui_rc_json_number_valid("01"));\nassert(!ui_rc_json_number_valid("1."));\nassert(!ui_rc_json_number_valid(".5"));\nassert(!ui_rc_json_number_valid("1e"));\nassert(!ui_rc_json_number_valid("NaN"));\nassert(!ui_rc_json_number_valid("1x"));' + "\nreturn 0;\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-c-") as tmp:
    src = Path(tmp) / "check.c"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)

```
