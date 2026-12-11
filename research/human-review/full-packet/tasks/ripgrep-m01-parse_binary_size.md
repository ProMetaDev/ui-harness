# ripgrep-m01-parse_binary_size

- repo: ripgrep
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/ripgrep-m01-parse_binary_size.py
- stability: flipped
- final3: status=done tv=0 changed=1

## Prompt

在 crates/cli/src/human.rs 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：pub fn ui_rc_parse_binary_size(value: &str) -> Option<u64>
行为：严格解析 ASCII 数字加可选后缀 B、KiB、MiB、GiB（后缀大小写不敏感， bare 数字等价 B）；倍率 1/1024/1048576/1073741824；拒绝空白、符号、空数字、未知后缀与溢出。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:ripgrep-m01-parse_binary_size:START
// UI_RC_BENCH:ripgrep-m01-parse_binary_size:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "crates/cli/src/human.rs"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "crates/cli/src/human.rs",
      "text": "// UI_RC_BENCH:ripgrep-m01-parse_binary_size:START"
    },
    {
      "path": "crates/cli/src/human.rs",
      "text": "pub fn ui_rc_parse_binary_size(value: &str) -> Option<u64>"
    }
  ],
  "answer_contains": [
    "ui_rc_parse_binary_size"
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

TASK = 'ripgrep-m01-parse_binary_size'
TARGET = 'crates/cli/src/human.rs'
NAME = 'ui_rc_parse_binary_size'
LANG = 'rust'
START = '// UI_RC_BENCH:ripgrep-m01-parse_binary_size:START'
END = '// UI_RC_BENCH:ripgrep-m01-parse_binary_size:END'
SIGNATURE = 'pub fn ui_rc_parse_binary_size(value: &str) -> Option<u64>'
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
source = block + "\nfn main() {\n" + 'assert_eq!(ui_rc_parse_binary_size("0"), Some(0));\nassert_eq!(ui_rc_parse_binary_size("1KiB"), Some(1024));\nassert_eq!(ui_rc_parse_binary_size("2mib"), Some(2 * 1024 * 1024));\nassert_eq!(ui_rc_parse_binary_size("1GiB"), Some(1024 * 1024 * 1024));\nassert_eq!(ui_rc_parse_binary_size(" 1"), None);\nassert_eq!(ui_rc_parse_binary_size("1K"), None);\nassert_eq!(ui_rc_parse_binary_size("18446744073709551615B"), Some(u64::MAX));\nassert_eq!(ui_rc_parse_binary_size("18446744073709551615KiB"), None);' + "\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-rust-") as tmp:
    src = Path(tmp) / "check.rs"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["rustc", "--edition=2021", "-Awarnings", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)

```
