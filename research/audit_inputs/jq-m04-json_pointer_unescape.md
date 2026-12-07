# jq-m04-json_pointer_unescape

- repo: jq
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/jq-m04-json_pointer_unescape.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 src/util.c 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：int ui_rc_json_pointer_unescape(const char *token, char *out, size_t cap)
行为：按 JSON Pointer 规则把 ~1 解码为 /、~0 解码为 ~；非法 ~ 序列返回 0；cap 含结尾 NUL，空间不足返回 0；成功写 NUL 结尾并返回 1。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:jq-m04-json_pointer_unescape:START
// UI_RC_BENCH:jq-m04-json_pointer_unescape:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "src/util.c"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "src/util.c",
      "text": "// UI_RC_BENCH:jq-m04-json_pointer_unescape:START"
    },
    {
      "path": "src/util.c",
      "text": "int ui_rc_json_pointer_unescape(const char *token, char *out, size_t cap)"
    }
  ],
  "answer_contains": [
    "ui_rc_json_pointer_unescape"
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

TASK = 'jq-m04-json_pointer_unescape'
TARGET = 'src/util.c'
NAME = 'ui_rc_json_pointer_unescape'
LANG = 'c'
START = '// UI_RC_BENCH:jq-m04-json_pointer_unescape:START'
END = '// UI_RC_BENCH:jq-m04-json_pointer_unescape:END'
SIGNATURE = 'int ui_rc_json_pointer_unescape(const char *token, char *out, size_t cap)'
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
source = "#include <assert.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n" + '#include <stddef.h>\n#include <string.h>' + "\n" + block + "\nint main(void) {\n" + 'char out[32];\nassert(ui_rc_json_pointer_unescape("a~1b~0c", out, sizeof(out)) && strcmp(out, "a/b~c") == 0);\nassert(ui_rc_json_pointer_unescape("", out, sizeof(out)) && out[0] == 0);\nassert(!ui_rc_json_pointer_unescape("a~2b", out, sizeof(out)));\nassert(!ui_rc_json_pointer_unescape("a~", out, sizeof(out)));\nassert(!ui_rc_json_pointer_unescape("abcd", out, 4));' + "\nreturn 0;\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-c-") as tmp:
    src = Path(tmp) / "check.c"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)

```
