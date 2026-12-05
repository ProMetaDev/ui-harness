#!/usr/bin/env bash
# 所有脚本共用的环境探测。被 source，不单独执行。
#
# 设计目标：**换一台机器、换一个目录，脚本仍然能跑**。
# 之前路径写死在 /mnt/x/dsh_ws/harness-v2 和 $HOME/ui，只有本机能用。

# 仓库根目录：以本文件位置为准，不看当前 cwd
UI_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export UI_ROOT

# 统一用 rustup 安装的 cargo。
# 踩过：系统 cargo（老版本）读不了 rustup cargo 生成的 lockfile v4，
# 报 "lock file version 4 requires -Znext-lockfile-bump"，看起来像仓库坏了。
if [ -x "$HOME/.cargo/bin/cargo" ]; then
  case ":$PATH:" in
    *":$HOME/.cargo/bin:"*) ;;
    *) export PATH="$HOME/.cargo/bin:$PATH" ;;
  esac
fi

# 构建副本（cargo 在 ext4 上快得多；Windows 挂载盘上编译会很慢）
export UI_BUILD_DIR="${UI_BUILD_DIR:-$HOME/ui}"
# 构建产物目录
export UI_TARGET_DIR="${UI_TARGET_DIR:-$HOME/ui-target}"
# 所有 cargo 调用统一落到这里：否则有的脚本用默认 target，产物会分裂成两份
export CARGO_TARGET_DIR="$UI_TARGET_DIR"
# 显式 UI_BIN 优先；否则跟随构建目录。否则外部 `UI_BIN=...` 会被静默覆盖，
# soak 可能拿旧二进制跑一整晚（0.4.0 首次 soak 就踩过）。
export UI_BIN="${UI_BIN:-$UI_TARGET_DIR/release/ui}"
# 构建副本也读主仓库的 git 元数据：版本号才反映真实提交（副本里没有 .git）
export UI_GIT_DIR="$UI_ROOT"

# WSL 里 worktree 的 .git 可能写着 Windows 路径（gitdir: X:/...），git 读不懂，
# 于是依赖 `git ls-files` / `git rev-parse` 的守卫就报出**假红**：
# verify_docs.sh 会说"文档引用了不入库的脚本"，而脚本其实好好在库里。
# 这里统一翻成 GIT_DIR/GIT_WORK_TREE；普通 checkout 上 git 本来就正常，自动跳过。
if ! git -C "$UI_ROOT" rev-parse --git-dir >/dev/null 2>&1 \
  && [ -f "$UI_ROOT/.git" ] && command -v wslpath >/dev/null 2>&1; then
  ui_gitdir=$(sed -n 's/^gitdir:[[:space:]]*//p' "$UI_ROOT/.git" | head -1)
  if [ -n "$ui_gitdir" ]; then
    export GIT_DIR="$(wslpath -u "$ui_gitdir")"
    export GIT_WORK_TREE="$UI_ROOT"
  fi
  unset ui_gitdir
fi
export UI_WIN_BIN="$UI_BUILD_DIR/target/x86_64-pc-windows-gnu/release/ui.exe"

# 找一个空闲端口：测试脚本不再写死 7802/7799 这类端口，避免残留进程导致偶发红
ui_free_port() {
  local base="${1:-17800}"
  if command -v python3 >/dev/null 2>&1; then
    python3 - "$base" <<'PY'
import socket, sys
base = int(sys.argv[1])
for p in range(base, base + 200):
    s = socket.socket()
    try:
        s.bind(("127.0.0.1", p))
        print(p)
        sys.exit(0)
    except OSError:
        continue
    finally:
        s.close()
print(base + 500)
PY
  else
    echo $((base + RANDOM % 500))
  fi
}

# 等端口可用（最多 6 秒）
ui_wait_port() {
  local port="$1"
  for _ in $(seq 1 60); do
    if curl -sf "http://127.0.0.1:$port/api/state" >/dev/null 2>&1; then
      return 0
    fi
    sleep 0.1
  done
  return 1
}
