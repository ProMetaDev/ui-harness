# serde-m03-parse_decimal_u64

- repo: serde
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/serde-m03-parse_decimal_u64.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 serde_core/src/lib.rs 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：pub fn ui_rc_parse_decimal_u64(value: &str) -> Option<u64>
行为：只接受非空 ASCII 十进制数字，允许前导零；拒绝符号、空白、非数字与溢出；按 checked 运算返回 Some，否则 None。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:serde-m03-parse_decimal_u64:START
// UI_RC_BENCH:serde-m03-parse_decimal_u64:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "serde_core/src/lib.rs"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "serde_core/src/lib.rs",
      "text": "// UI_RC_BENCH:serde-m03-parse_decimal_u64:START"
    },
    {
      "path": "serde_core/src/lib.rs",
      "text": "pub fn ui_rc_parse_decimal_u64(value: &str) -> Option<u64>"
    }
  ],
  "answer_contains": [
    "ui_rc_parse_decimal_u64"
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

TASK = 'serde-m03-parse_decimal_u64'
TARGET = 'serde_core/src/lib.rs'
NAME = 'ui_rc_parse_decimal_u64'
LANG = 'rust'
START = '// UI_RC_BENCH:serde-m03-parse_decimal_u64:START'
END = '// UI_RC_BENCH:serde-m03-parse_decimal_u64:END'
SIGNATURE = 'pub fn ui_rc_parse_decimal_u64(value: &str) -> Option<u64>'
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
source = block + "\nfn main() {\n" + 'assert_eq!(ui_rc_parse_decimal_u64("00042"), Some(42));\nassert_eq!(ui_rc_parse_decimal_u64("18446744073709551615"), Some(u64::MAX));\nassert_eq!(ui_rc_parse_decimal_u64("18446744073709551616"), None);\nassert_eq!(ui_rc_parse_decimal_u64(""), None);\nassert_eq!(ui_rc_parse_decimal_u64("+1"), None);\nassert_eq!(ui_rc_parse_decimal_u64(" 1"), None);' + "\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-rust-") as tmp:
    src = Path(tmp) / "check.rs"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["rustc", "--edition=2021", "-Awarnings", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)

```
