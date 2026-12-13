# 长跑（soak）

> 脚本：[tools/soak_long.sh](tools/soak_long.sh) / [tools/soak_status.sh](tools/soak_status.sh)

## 24h 运行

```bash
UI_SOAK_SECONDS=86400 \
UI_SOAK_INTERVAL=10 \
UI_SOAK_WS=$HOME/ui-soak-24h \
UI_SOAK_LOG=$HOME/ui-soak-24h.log \
UI_SOAK_STATE=$HOME/ui-soak-24h-state.json \
bash tools/soak_long.sh
```

> 不要把 workspace/state/log 放 `/tmp`：WSL 重启会清空 `/tmp`，state 会指向
> 不存在的 workspace。放 `$HOME` 或其他持久 Linux 路径。

- 每轮 `ui run --mock` + `ui verify`；
- 每轮写 state；
- 失败写 `phase=failed`，进程退出非零；
- Ctrl-C/TERM 写 `phase=interrupted`，可续跑；
- 结束写 `phase=passed`。

> 二进制选择：显式 `UI_BIN` 优先；未设置时跟随 `UI_TARGET_DIR`（默认
> `$HOME/ui-target`）。`tools/env.sh` 不再无条件覆盖外部 `UI_BIN`。
> 跑 0.4.0 时建议显式设置 `UI_TARGET_DIR=/home/fairy/ui-release040-target`，
> 并在启动后用 `jq -r .binary` 或 `grep binary` 核对 state。

## 断点续跑

```bash
UI_SOAK_RESUME=1 \
UI_SOAK_SECONDS=86400 \
UI_SOAK_INTERVAL=10 \
UI_SOAK_WS=$HOME/ui-soak-24h \
UI_SOAK_LOG=$HOME/ui-soak-24h.log \
UI_SOAK_STATE=$HOME/ui-soak-24h-state.json \
bash tools/soak_long.sh
```

规则：

- 保留 workspace / journal / 轮次，不重新 `rm -rf`；
- 只把 `phase=interrupted` 或 `running` 当作可续；
- **停机时间不算已跑时间**：续跑按上次 `updatedAt - startedAt` 的活跃时长回拨；
- `phase=failed` 默认拒绝续跑；确认要续需 `UI_SOAK_RESUME_FAILED=1`；
- 二进制路径必须一致，否则拒绝续跑；
- 24h 必须是**累计活跃 24h**；如果机器关机，恢复后继续补足剩余活跃时间。

## 后台运行

不需要一直开着终端：

```bash
nohup env UI_SOAK_SECONDS=86400 ... \
  bash tools/soak_long.sh >/tmp/ui-soak-nohup.out 2>&1 &
```

但机器/WSL 本身仍要保持运行；不能靠“进程在后台”跨越关机。

## 状态检查

```bash
bash tools/soak_status.sh /tmp/ui-soak-24h-state.json
```

- `phase=passed`：0；
- `phase=failed`：2；
- `phase=interrupted`：1（可续跑）；
- `running` 但心跳超过 `max(3*interval, 300s)`：1；
- 进程还在但不再推进会被识别，不把“活着”当“健康”。

## 当前进度

- 2h soak：`phase=passed`，1429 轮，0 失败；
- 24h soak（0.3.0 基线二进制）：`phase=passed`，8580 轮，0 失败/0 超时；
  - journal 34320 事件，链完整；
  - RSS median 4540KB，max 4812KB，fd 5–8；
  - 期间经历关机与断点续跑，停机时间未计入；
  - **注意**：该次跑的是 P0/P1/P2 修复前的二进制；最终发布版仍需重跑 24h。
- 24h soak（0.3.0 初步 RC，`16ac9c0`）：**已作废**（被后续 P1/安全修复取代，未通过）；
  - 2026-11-28 02:00 UTC 启动，安全复核发现两项 P1 后在 70 轮、0 失败时中断；
  - 这不是最终验收二进制；P1 修复后必须重新冻结并启动新的 24h，不能续跑这份旧二进制；
  - 初步冻结二进制 SHA-256：`852725855d11bf76917df972a723736105e23e6b62f6ca512cd7278961bd0868`；
  - workspace/journal/state/log 位于 WSL 持久目录
    `/home/fairy/ui-release-evidence/0.3.0-16ac9c0/soak/`，不放 `/tmp`；
  - 末态为 `phase=interrupted`，`lastError=interrupted by signal (round=70)`，runner 已停止。
- 24h soak（0.3.0 最终 v4 RC，`ff19617`）：`phase=passed`，8470 轮，0 失败/0 超时；
  - 2026-11-29 启动，使用内核哈希元数据脱敏修复后从干净提交重新冻结的 Linux release；
  - 二进制 SHA-256：`e5140d8240f2b51efadc1c4d73b1359f2aa92b536f3e65379f78d3fff0051607`；
  - 累计活跃 86407 秒；workspace/journal/state/log 位于 WSL 持久目录
    `/home/fairy/ui-release-evidence/0.3.0-final-rust1.100-clean-20261128-v4/soak/`；
  - journal 33880 事件，哈希链完整；末期 `lastRound` run 5000KB / verify 4216KB，fd 8/6，
    无残留 soak/ui 进程；
  - 期间经历多次关机与断点续跑，停机时间未计入；v2/v3 RC 因后续安全修复作废，不承接本次最终验收。

## 边界

- mock 模型，不是真实 provider 成本/限流；
- 只检查 journal 链、进程、基本 RSS/fd，不是完整资源剖析；
- 续跑不会补回停机时间，只补剩余活跃时长；
- 机器关机期间不计入 24h；
- 可能关机时不要把 workspace/state 放 `/tmp`：改用 `$HOME/ui-soak-...`，避免
  WSL 重启或 tmp 清理把证据删掉；
- 系统睡眠可能被计入活跃时长，跑的时候不要让机器休眠。
