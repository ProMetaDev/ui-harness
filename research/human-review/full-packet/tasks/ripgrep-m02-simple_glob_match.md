# ripgrep-m02-simple_glob_match

- repo: ripgrep
- category: code-modification
- check: /home/fairy/ui-bench/0.3.0-16ac9c0/checks/ripgrep-m02-simple_glob_match.py
- stability: stable_pass
- final3: status=done tv=0 changed=1

## Prompt

在 crates/globset/src/glob.rs 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：pub fn ui_rc_simple_glob_match(pattern: &str, text: &str) -> bool
行为：实现按字节、区分大小写的完整 glob 匹配：* 匹配任意长度字节序列，? 匹配恰好一个字节，其余字符按字面量；不支持转义、字符类或 ** 特例。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:ripgrep-m02-simple_glob_match:START
// UI_RC_BENCH:ripgrep-m02-simple_glob_match:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。

## Expect

```json
{
  "changed": [
    "crates/globset/src/glob.rs"
  ],
  "no_extra_changes": true,
  "contains": [
    {
      "path": "crates/globset/src/glob.rs",
      "text": "// UI_RC_BENCH:ripgrep-m02-simple_glob_match:START"
    },
    {
      "path": "crates/globset/src/glob.rs",
      "text": "pub fn ui_rc_simple_glob_match(pattern: &str, text: &str) -> bool"
    }
  ],
  "answer_contains": [
    "ui_rc_simple_glob_match"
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

TASK = 'ripgrep-m02-simple_glob_match'
TARGET = 'crates/globset/src/glob.rs'
NAME = 'ui_rc_simple_glob_match'
LANG = 'rust'
START = '// UI_RC_BENCH:ripgrep-m02-simple_glob_match:START'
END = '// UI_RC_BENCH:ripgrep-m02-simple_glob_match:END'
SIGNATURE = 'pub fn ui_rc_simple_glob_match(pattern: &str, text: &str) -> bool'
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
source = block + "\nfn main() {\n" + 'assert!(ui_rc_simple_glob_match("*.rs", "main.rs"));\nassert!(ui_rc_simple_glob_match("a?c", "abc"));\nassert!(!ui_rc_simple_glob_match("a?c", "ac"));\nassert!(ui_rc_simple_glob_match("**", "é"));\nassert!(!ui_rc_simple_glob_match("A*", "abc"));' + "\n}\n"
with tempfile.TemporaryDirectory(prefix="ui-rc-rust-") as tmp:
    src = Path(tmp) / "check.rs"
    exe = Path(tmp) / "check"
    src.write_text(source, encoding="utf-8")
    subprocess.run(["rustc", "--edition=2021", "-Awarnings", str(src), "-o", str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
print("PASS " + TASK)

```
