# serde-m01-utf8_prefix

- repo: serde
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/serde-m01-utf8_prefix.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 serde_core/src/lib.rs 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：pub fn ui_rc_utf8_prefix(bytes: &[u8], max_chars: usize) -> String
行为：先用 String::from_utf8_lossy 解释字节，再按 Unicode char 取前 max_chars 个字符；max_chars=0 返回空串，不得按字节截断。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:serde-m01-utf8_prefix:START
// UI_RC_BENCH:serde-m01-utf8_prefix:END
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
      "text": "// UI_RC_BENCH:serde-m01-utf8_prefix:START"
    },
    {
      "path": "serde_core/src/lib.rs",
      "text": "pub fn ui_rc_utf8_prefix(bytes: &[u8], max_chars: usize) -> String"
    }
  ],
  "answer_contains": [
    "ui_rc_utf8_prefix"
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

TASK = 'serde-m01-utf8_prefix'
TARGET = 'serde_core/src/lib.rs'
NAME = 'ui_rc_utf8_prefix'
LANG = 'rust'
START = '// UI_RC_BENCH:serde-m01-utf8_prefix:START'
END = '// UI_RC_BENCH:serde-m01-utf8_prefix:END'
SIGNATURE = 'pub fn ui_rc_utf8_prefix(bytes: &[u8], max_chars: usize) -> String'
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
source = block + "\nfn main() {\n" + 'assert_eq!(ui_rc_utf8_prefix(b"hello", 3), "hel");\nassert_eq!(ui_rc_utf8_prefix("é中x".as_bytes(), 2), "é中");\nassert_eq!(ui_rc_utf8_prefix(b"\\xffa", 2), "\\u{fffd}a");\nassert_eq!(ui_rc_utf8_prefix(b"abc", 0), "");' + "\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-rust-") as tmp:
    src = Path(tmp) / "check.rs"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["rustc", "--edition=2021", "-Awarnings", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)

```
