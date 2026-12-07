# jq-m03-utf8_valid

- repo: jq
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/jq-m03-utf8_valid.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 src/util.c 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：int ui_rc_utf8_valid(const unsigned char *s, size_t len)
行为：严格验证 UTF-8：拒绝截断、C0/C1 过载编码、代理区 U+D800..DFFF、>U+10FFFF 与非法续字节；允许 NUL 字节，因为长度显式给定。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:jq-m03-utf8_valid:START
// UI_RC_BENCH:jq-m03-utf8_valid:END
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
      "text": "// UI_RC_BENCH:jq-m03-utf8_valid:START"
    },
    {
      "path": "src/util.c",
      "text": "int ui_rc_utf8_valid(const unsigned char *s, size_t len)"
    }
  ],
  "answer_contains": [
    "ui_rc_utf8_valid"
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

TASK = 'jq-m03-utf8_valid'
TARGET = 'src/util.c'
NAME = 'ui_rc_utf8_valid'
LANG = 'c'
START = '// UI_RC_BENCH:jq-m03-utf8_valid:START'
END = '// UI_RC_BENCH:jq-m03-utf8_valid:END'
SIGNATURE = 'int ui_rc_utf8_valid(const unsigned char *s, size_t len)'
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
source = "#include <assert.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n" + '#include <stddef.h>' + "\n" + block + "\nint main(void) {\n" + 'const unsigned char good[] = {0x41, 0xC3, 0xA9, 0xF0, 0x90, 0x80, 0x80, 0};\nconst unsigned char overlong[] = {0xC0, 0x80};\nconst unsigned char surrogate[] = {0xED, 0xA0, 0x80};\nconst unsigned char high[] = {0xF4, 0x90, 0x80, 0x80};\nconst unsigned char trunc[] = {0xE2, 0x82};\nassert(ui_rc_utf8_valid(good, sizeof(good)));\nassert(!ui_rc_utf8_valid(overlong, sizeof(overlong)));\nassert(!ui_rc_utf8_valid(surrogate, sizeof(surrogate)));\nassert(!ui_rc_utf8_valid(high, sizeof(high)));\nassert(!ui_rc_utf8_valid(trunc, sizeof(trunc)));' + "\nreturn 0;\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-c-") as tmp:
    src = Path(tmp) / "check.c"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["gcc", "-std=c11", "-Wall", "-Wextra", "-Werror", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)

```
