#!/usr/bin/env bash
# 重新生成 docs/23 的「硬指标」表与快照元信息。
#
# 以前这里靠一个 old_table 字符串 assert：文档一改，脚本就崩，状态页只能手改并继续漂。
# 现在按「# 完成度快照」标题和「## 硬指标」小节定位并整段替换，不依赖旧表内容；
# 文档其余部分（分项完成度、仍未解决等人工判断）原样保留。
#
# 用法：
#   bash tools/status_doc.sh
#   STATUS_TESTS=399 bash tools/status_doc.sh    # 已有测试结果时跳过 cargo
#   STATUS_DATE=2026-11-27 bash tools/status_doc.sh
#
# 数字来源：tools/count_tests.sh（cargo test 汇总）、tools/debug.sh 的 run 行、
# docs/*.md 计数、源码/测试行数与 git。任何一项取不到都不会让脚本崩：
# 测试数会沿用上一次快照并在文档里明确标注，git 不可用时写 "?"。
set -uo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/env.sh"
cd "$UI_ROOT"

# worktree 里 `.git` 指向 Windows 路径的兜底在 env.sh 里统一处理，这里不再重复。

is_num() {
  case "${1:-}" in
    '' | *[!0-9]*) return 1 ;;
    *) return 0 ;;
  esac
}

DATE="${STATUS_DATE:-$(date +%F)}"
VERSION=$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' Cargo.toml | head -1)
[ -n "$VERSION" ] || VERSION="unknown"

GATES=$(grep -c '^run ' tools/debug.sh 2>/dev/null)
is_num "$GATES" || GATES=0
# 内置工具数从唯一的清单来源算，不再手抄：registry() 里每个 Tool 都以
# `name: "xxx",` 起头（本文件上面那条 cite 也钉着 registry 的位置）。
# 减去 MCP 与插件网关两个入口——文档把它们单列在「+ MCP + 插件网关」里。
# 工具数只能从**唯一清单**里数：`registry()` 函数体内那些 `name: "…"`。
# 踩过两代坑：①写死数字（0.3.1 加了 `fs_append` 就成了假话）；②对整个
# tools.rs 数 `name:` 再减一个魔数——`plan` 这种函数外的 `name:` 一多就偏，
# 实测把 14 数成了 13。所以限定在 `pub fn registry()` 到它的收尾 `]` 之间；
# 收尾必须按缩进认（`^    ]`），函数体里的 `vec![…]`/`&[…]` 闭合也是 `]`，
# 只写 `^\s*]$` 会在第 5 个工具那里提前收工。
TOOLS=$(awk '
  /^pub fn registry\(\)/ { inreg = 1; next }
  inreg && /^ {4}\][[:space:]]*$/ { exit }
  inreg && /^[[:space:]]+name: "[a-z_]+",/ { c++ }
  END { print c + 0 }
' ui-core/src/tools.rs 2>/dev/null)
is_num "$TOOLS" || TOOLS=0
DOCS=$(find docs -maxdepth 1 -type f -name '*.md' | wc -l | tr -d ' ')
CORE=$(cat ui-core/src/*.rs 2>/dev/null | wc -l | tr -d ' ')
CLI=$(cat ui-cli/src/*.rs 2>/dev/null | wc -l | tr -d ' ')
TL=$(cat ui-core/tests/*.rs ui-cli/tests/*.rs 2>/dev/null | wc -l | tr -d ' ')
COMMITS=$(git rev-list --count HEAD 2>/dev/null)
is_num "$COMMITS" || COMMITS="?"
TAGS=$(git tag 2>/dev/null | wc -l | tr -d ' ')
is_num "$TAGS" || TAGS="?"
# 「最新标签」= 版本号最高的那个，不是「离 HEAD 最近的祖先标签」。
# 踩过：在 v0.3.0 之前的分支上 `git describe --tags --abbrev=0` 给的是 v0.2.2，
# 于是 docs/23 写着"最新 v0.2.2"，而 v0.3.0 其实早就发出去了。
LATEST=$(git tag --sort=-v:refname 2>/dev/null | head -1)
[ -n "$LATEST" ] || LATEST="无"

# 测试数：显式覆盖 > 现跑 cargo > 沿用快照。cargo 缺失时不让脚本失败。
CAVEAT=""
if is_num "${STATUS_TESTS:-}"; then
  TESTS="$STATUS_TESTS"
elif TESTS=$(bash tools/count_tests.sh 2>/dev/null | tail -1 | awk '{print $3}') && is_num "$TESTS"; then
  :
else
  TESTS=$(sed -n 's/^| 测试 | \*\*\([0-9][0-9]*\) 个\*\*.*/\1/p' docs/23-status.md | head -1)
  is_num "$TESTS" || TESTS=0
  CAVEAT='本机未能重跑 `tools/count_tests.sh`，测试数沿用上一次快照；要刷新当前值请在有 cargo 的环境重跑本脚本。'
fi

python3 - "$DATE" "$VERSION" "$TESTS" "$CORE" "$CLI" "$TL" "$GATES" "$DOCS" "$COMMITS" "$TAGS" "$LATEST" "$CAVEAT" "$TOOLS" <<'PY'
import io
import re
import sys

(date, version, tests, core, cli, tl, gates, docs, commits, tags, latest, caveat, tools) = sys.argv[1:14]

p = 'docs/23-status.md'
t = io.open(p, encoding='utf-8').read()
orig = t

note = (
    '> 本文档的**硬指标**由 `bash tools/status_doc.sh` 生成'
    f'（{date} 快照 · {version}），不要手改；\n'
    '> 分项完成度与「仍未解决」是人工判断，不由脚本生成。\n'
    '> 数字来源：`tools/count_tests.sh`、`tools/debug.sh` 的 `run` 行、`docs/*.md` 计数与 git。\n'
)
if caveat:
    note += f'> **注意**：{caveat}\n'

m = re.search(r'^## 硬指标[ \t]*$', t, re.M)
if not m:
    sys.stderr.write('docs/23 缺少「## 硬指标」小节，拒绝改写\n')
    raise SystemExit(2)

head = t[:m.start()]
title = re.match(r'^# 完成度快照[^\n]*\n', head)
if not title:
    sys.stderr.write('docs/23 缺少「# 完成度快照」标题，拒绝改写\n')
    raise SystemExit(2)

new_head = f'# 完成度快照（{date} 快照 · {version}）\n\n{note}\n'

# 硬指标小节从标题后到下一个二级标题（或文件末尾）整段替换，不依赖旧表字符串。
after = t[m.end():]
nxt = re.search(r'^## ', after, re.M)
body_end = m.end() + (nxt.start() if nxt else len(after))

table = (
    '| 指标 | 数值 |\n'
    '|---|---|\n'
    f'| Rust 代码 | **{core} 行** core + **{cli} 行** cli（零第三方依赖） |\n'
    f'| 测试 | **{tests} 个**（{tl} 行测试代码） |\n'
    f'| 门禁 | **{gates} 项**（`bash tools/debug.sh`） |\n'
    f'| 工具 | **{tools} 个** + MCP + 插件网关（清单只有一份：`ui-core/src/tools.rs` 的 `registry()`） |\n'
    f'| 文档 | **{docs} 篇**（另有 `tools/README.md` 索引） |\n'
    f'| 提交 / 标签 | {commits} 个 / {tags} 个标签（最新 `{latest}`） |\n'
    f'| CI | GitHub Actions 三个 job：`linux`（{gates} 项门禁，含文档一致性与隐私两档）'
    '+ `windows`（交叉编译）+ `windows-runtime`（Windows 实机进程树验证） |\n'
)

new = new_head + '## 硬指标\n\n' + table + '\n' + t[body_end:]

if new == orig:
    print('docs/23 无变化')
else:
    io.open(p, 'w', encoding='utf-8', newline='\n').write(new)
    print(f'docs/23 已更新：{date} · {version} · 测试 {tests} · 门禁 {gates} · 文档 {docs}')
PY
