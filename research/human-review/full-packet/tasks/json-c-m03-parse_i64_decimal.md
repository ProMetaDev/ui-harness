# json-c-m03-parse_i64_decimal

- repo: json-c
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/json-c-m03-parse_i64_decimal.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 json_tokener.c 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：int ui_rc_parse_i64_decimal(const char *text, int64_t *out)
行为：严格解析十进制 int64_t：可选单个 -，后跟至少一位 ASCII 数字；拒绝 +、空白、空串和溢出；成功写 out 并返回 1。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:json-c-m03-parse_i64_decimal:START
// UI_RC_BENCH:json-c-m03-parse_i64_decimal:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "json_tokener.c"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "json_tokener.c",
      "text": "// UI_RC_BENCH:json-c-m03-parse_i64_decimal:START"
    },
    {
      "path": "json_tokener.c",
      "text": "int ui_rc_parse_i64_decimal(const char *text, int64_t *out)"
    }
  ],
  "answer_contains": [
    "ui_rc_parse_i64_decimal"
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

TASK = 'json-c-m03-parse_i64_decimal'
TARGET = 'json_tokener.c'
NAME = 'ui_rc_parse_i64_decimal'
LANG = 'c'
START = '// UI_RC_BENCH:json-c-m03-parse_i64_decimal:START'
END = '// UI_RC_BENCH:json-c-m03-parse_i64_decimal:END'
SIGNATURE = 'int ui_rc_parse_i64_decimal(const char *text, int64_t *out)'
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
source = "#include <assert.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n" + '#include <stdint.h>' + "\n" + block + "\nint main(void) {\n" + 'int64_t value = 0;\nassert(ui_rc_parse_i64_decimal("123", &value) && value == 123);\nassert(ui_rc_parse_i64_decimal("-123", &value) && value == -123);\nassert(ui_rc_parse_i64_decimal("9223372036854775807", &value) && value == INT64_MAX);\nassert(ui_rc_parse_i64_decimal("-9223372036854775808", &value) && value == INT64_MIN);\nassert(!ui_rc_parse_i64_decimal("9223372036854775808", &value));\nassert(!ui_rc_parse_i64_decimal("+1", &value));\nassert(!ui_rc_parse_i64_decimal("1 ", &value));' + "\nreturn 0;\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-c-") as tmp:
    src = Path(tmp) / "check.c"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)

```
