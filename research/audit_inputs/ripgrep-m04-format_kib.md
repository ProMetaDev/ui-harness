# ripgrep-m04-format_kib

- repo: ripgrep
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/ripgrep-m04-format_kib.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 crates/cli/src/human.rs 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：pub fn ui_rc_format_kib(bytes: u64) -> String
行为：小于 1024 返回 "<N> B"；否则按 KiB 返回整数部分和截断的一位小数，格式 "<whole>.<tenth> KiB"，例如 1536 -> "1.5 KiB"，1024 -> "1.0 KiB"。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:ripgrep-m04-format_kib:START
// UI_RC_BENCH:ripgrep-m04-format_kib:END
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
      "text": "// UI_RC_BENCH:ripgrep-m04-format_kib:START"
    },
    {
      "path": "crates/cli/src/human.rs",
      "text": "pub fn ui_rc_format_kib(bytes: u64) -> String"
    }
  ],
  "answer_contains": [
    "ui_rc_format_kib"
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

TASK = 'ripgrep-m04-format_kib'
TARGET = 'crates/cli/src/human.rs'
NAME = 'ui_rc_format_kib'
LANG = 'rust'
START = '// UI_RC_BENCH:ripgrep-m04-format_kib:START'
END = '// UI_RC_BENCH:ripgrep-m04-format_kib:END'
SIGNATURE = 'pub fn ui_rc_format_kib(bytes: u64) -> String'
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
source = block + "\nfn main() {\n" + 'assert_eq!(ui_rc_format_kib(0), "0 B");\nassert_eq!(ui_rc_format_kib(1023), "1023 B");\nassert_eq!(ui_rc_format_kib(1024), "1.0 KiB");\nassert_eq!(ui_rc_format_kib(1536), "1.5 KiB");\nassert_eq!(ui_rc_format_kib(1048576), "1024.0 KiB");' + "\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-rust-") as tmp:
    src = Path(tmp) / "check.rs"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["rustc", "--edition=2021", "-Awarnings", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)

```
