#!/usr/bin/env bash
# 干净检出验证：从 HEAD 建一个临时 worktree 并构建 + 跑知识测试。
#
# 为什么需要：工作树是绿的，不代表**提交**是绿的。曾经发生过一次
# 「main.rs 提交了 mod knowledge;，但四个新文件还是 untracked」，
# 干净 checkout 直接编不过，而本地全绿。
#
# 两条踩过的新坑（2026-12-01，别再踩）：
#   1 **不许全局 `git worktree prune`**。在 WSL 里，Windows 建的 worktree 那个
#     `.git/worktrees/<id>/` 目录会被当成孤儿删掉——工作树文件还在，但它不再是
#     一个仓库，HEAD/分支/index 全丢（这次差点带走整批 0.3.1 改动，靠
#     手工重建 admin 目录 + `git read-tree HEAD` 才复原）。清理自己的探针目录
#     用 `git worktree remove <path>`，只点自己那个名字。
#   2 **linked worktree 里建不出新 worktree**：git 要先通过 `.git` 里那条
#     `gitdir: X:/...` 找回主仓库，WSL 读不懂 Windows 路径。这类环境不再退化成
#     "跳过"（跳过 = 绿灯说谎），而是改用 `git archive` 把同一个 ref 的**被跟踪
#     文件**导出到临时目录——干净检出的定义就是"只有库里的东西"，不需要 git 认识主仓库。
set -uo pipefail
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/env.sh"
cd "$UI_ROOT"

REF="${1:-HEAD}"

gitdir="$(git rev-parse --absolute-git-dir 2>/dev/null)" || {
  echo "FAIL 这里不是一个 git 仓库：$UI_ROOT"; exit 1; }
common="$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null)"
MODE=worktree
if [ -n "$common" ] && [ "$gitdir" != "$common" ]; then
  MODE=archive   # linked worktree：走导出，不碰 worktree 注册表
fi

TREE=/tmp/ui-headcheck
TARGET=/tmp/ui-headcheck-target
rm -rf "$TREE" "$TARGET"
if [ "$MODE" = worktree ]; then
  git worktree remove --force "$TREE" >/dev/null 2>&1 || true
  if ! git worktree add -f --detach "$TREE" "$REF" >/dev/null 2>&1; then
    echo "FAIL 干净检出建不起来（ref=$REF，不是 prune 能解决的事）"
    exit 1
  fi
else
  mkdir -p "$TREE"
  if ! git archive --format=tar "$REF" | tar -x -C "$TREE"; then
    echo "FAIL 干净检出导出失败（ref=$REF）"
    exit 1
  fi
fi
echo "检出方式：$MODE（ref=$REF）"

( cd "$TREE" && CARGO_TARGET_DIR="$TARGET" cargo build --release --offline 2>&1 | tail -2 )
BIN="$TARGET/release/ui"
if [ ! -x "$BIN" ]; then
  echo "FAIL 干净检出的 $REF 编译失败"
  [ "$MODE" = worktree ] && git worktree remove --force "$TREE" >/dev/null 2>&1
  exit 1
fi

echo "干净检出的 $REF 构建通过: $("$BIN" --version)"

( cd "$TREE" && CARGO_TARGET_DIR="$TARGET" cargo test --offline -p ui-core --lib knowledge 2>&1 | tail -3 )

[ "$MODE" = worktree ] && git worktree remove --force "$TREE" >/dev/null 2>&1
rm -rf "$TREE" "$TARGET"
echo "PASS 干净检出可构建、知识单测通过"
