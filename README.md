# ui

[![ci](https://github.com/ProMetaDev/ui-harness/actions/workflows/ci.yml/badge.svg)](https://github.com/ProMetaDev/ui-harness/actions/workflows/ci.yml)

**把 agent 的每一步变成可审计的执行记录**：可校验、可回放、可崩溃对账。
Rust 内核，零第三方依赖；网页端、背景板、字体全部随单二进制走，不依赖 CDN。

---

> **当前版本 0.5.20：任务失败后 HASH CHAIN 不再停在 LIVE。**
> 这是 prerelease，不是 1.0；1.0 准入条件见 [docs/34](docs/34-versioning.md)。
> 0.5.20 修复真实 Chrome 自测发现的任务失败后链状态停在 `LIVE`；详见 [docs/92](docs/92-v0.5.20.md)。
> 0.5.19 固定 Rust 1.100.1，并在真实 Windows 上启动 Ubuntu 交叉编译的 `ui.exe`；详见 [docs/91](docs/91-v0.5.19.md)。
> 0.5.18 修复取消工具仍显示失败、`ui setup` 粘贴带引号路径，以及 docs/56 重号；详见 [docs/90](docs/90-v0.5.18.md)。
> 0.5.17 修复任务失败被误显示为 HASH CHAIN ERROR、取消后链状态残留、主题/mascot 跨端口和 API key 隐藏输入；详见 [docs/88](docs/88-v0.5.17.md)。
> 0.5.16 增加页面内 token 预算 / `maxTokens`、重复搜索查询收敛、85% 预算提醒和项目 pytest/venv 环境提示；详见 [docs/87](docs/87-v0.5.16.md)。
> 0.5.15 修复 Windows `ui setup` 的 `\\?\` 适配器路径 EISDIR、旧 provider 配置兼容、工作台会话/文件树/审阅/取消状态同步和写要求事件显示；详见 [docs/86](docs/86-v0.5.15.md)。
> 0.5.14 修复四轮评审的 2 项 P0、3 项 P1；详见 [docs/84](docs/84-v0.5.14.md)。
> 最近公开 tag：`v0.5.20`。完整版本履历见 [CHANGELOG.md](CHANGELOG.md)，设计笔记索引见 [docs/README.md](docs/README.md)。

## 它解决什么问题

大多数 coding agent 的日志是**调试输出**：出事之后才知道它做过什么，而且只能看它自己愿意说的部分。

`ui` 把日志当成**执行记录**：

| 你的处境 | 普通 agent | ui |
|---|---|---|
| "它到底改了哪些文件？" | 只有 tool 调用的摘要 | 精确到路径与哈希，`replay` 可查；shell 这类通道用 `effect/observed` 记录**实际改动** |
| "这个结论现在还成立吗？" | 无记录 | `ui lab verify` 逐条核对产物哈希、输入版本与结论 |
| "崩溃了，中间那步做完没有？" | 不知道 | 哈希链 + `ui resume` 对账未完成的调用 |
| "这条命令当时该不该放行？" | 只有当下的判断 | 三种模式的判定与日志格式解耦，`ui audit --as strict` 可以**事后重判**历史 |

## 安装

### 系统要求

- Windows x86_64 或 Linux x86_64（macOS 暂未提供预编译包）；
- 默认适配器需要 **Node.js 18+**（先跑 `node -v`）；
- 需要你自己的 OpenAI 兼容模型 API；不需要把 key 发给维护者。

### Windows x86_64

```powershell
Expand-Archive .\ui-0.5.20-windows-x86_64.zip .\ui
cd .\ui\ui-0.5.20-windows-x86_64
.\ui.exe --version
.\ui.exe doctor
```

### Linux x86_64

```bash
sha256sum -c SHA256SUMS
tar -xzf ui-0.5.20-linux-x86_64.tar.gz
cd ui-0.5.20-linux-x86_64
./ui --version
./ui doctor
```

从源码构建：

```bash
cargo build --release -p ui-cli
```

完整说明：[docs/63-install.md](docs/63-install.md)

## 首次使用

先让 `ui setup` 把 provider 配置写到**用户主目录**（不是工作区，克隆仓库不会自带可执行 provider）：

```bash
# Linux：在解压目录执行
./ui setup
./ui serve --workspace /path/to/your-project --port 7788

# Windows PowerShell：在解压目录执行
.\ui.exe setup
.\ui.exe serve --workspace D:\code\your-project --port 7788
```

- `ui setup` 默认写入 `~/.ui/providers.json`（Windows 为 `%USERPROFILE%\.ui\providers.json`）；
- 首次 `ui setup` 时 base_url 填到 `/v1` 即可，不要填完整的 `/v1/chat/completions`；
- 终端打印的 `http://127.0.0.1:7788/?t=...` 需要先打开一次，浏览器才会写入登录 Cookie；
- 显式 `--providers FILE` 仍可覆盖默认配置；不要在工作区里放可执行的 `providers.json`。

完整说明：[docs/65-first-run.md](docs/65-first-run.md)

## 30 秒上手

想先**看效果**再决定要不要装？不用 Rust、不用模型，30 秒：

```bash
bash tools/demo-audit.sh   # 跑一轮 → 回放 → 校验 → 篡改 → 发现 → 修复
```

完整解说（真实输出逐步注释）：[docs/quickstart.md](docs/quickstart.md)

装好了再跑这些：

```bash
bash tools/bootstrap.sh   # 先看还缺什么（需要 Rust；其余逐项说明）
bash tools/test.sh        # 全量测试（数量以脚本输出为准）
bash tools/debug.sh       # 门禁：构建 + 端到端 + 攻击场景 + 跨平台（项数以脚本输出为准）
```

```
$ ui --version
ui 0.5.20 (commit <当前 commit>, built <构建日期>)
```

网页端（四个工作台：对话 / 工作区 / 能力 / 实验室）：

```bash
cargo build --release
./target/release/ui serve --workspace . --port 7788
# 打开终端打印的 http://127.0.0.1:7788/?t=…
```

真实模型接上就能用（任何 OpenAI 兼容端点）：

```bash
# secrets/astra.json: {"base_url": "...", "api_key": "...", "model": "..."}
UI_MODEL_CMD="node tools/chat_compat.mjs" ui run --task "把 hello.txt 写出来" --yes
```

## 变更审阅与代码索引

Agent 改文件后，不再只能翻聊天记录：

```bash
ui run --task "改代码" --checkpoint --yes   # 开跑前留基线（每个 turn 首次写操作也会自动留）
ui diff                                    # 文件级 diff
ui review --checkpoint cp-...              # 列出 hunk
ui review --checkpoint cp-... --accept src/main.rs#1 --yes
ui revert --checkpoint cp-... --path src/main.rs --yes
ui restore --checkpoint cp-... --prune --yes
```

- 自动 checkpoint 跳过 `.env*`、私钥/证书、`secrets/` 与 `--private` 路径；
- review/revert 写 journal，Web 端有「变更」面板和历史；
- 内容完全相同的 rename 会识别为 `renamed`；
- `restore --prune` 才会删除 checkpoint 后新增的文件。

大仓库上下文：

```bash
ui index                 # 文件/符号索引，写入 .ui/index/manifest.json
ui index --incremental   # 按 size+mtime 复用未变文件
ui index --query "run_turn"
```

prompt 只注入“相关文件地图”，不注入正文；索引不存在时行为不变。详见
[docs/39](docs/39-checkpoint-diff.md)、[docs/40](docs/40-code-index.md)。

## 企业基础（可选 L2）

核心仍是 Rust std-only；下面这些需要显式安装/启动：

```bash
# 受信代理模式：必须同时给共享密钥，否则 fail closed
ui serve --port 7788 --trusted-proxy loopback --trusted-proxy-secret "$PROXY_SECRET"

# Postgres 事件/任务/审批 adapter（需要 psql/Docker）
bash adapters/postgres/migrate.sh
bash adapters/postgres/import.sh .ui/journal.jsonl default w1

# 容器 runner（需要 Docker）
python3 adapters/runner/runner.py --port 18089 \
  --workspace-root /srv/ui/workspaces --token "$RUNNER_TOKEN"

# OIDC userinfo 适配层（stdlib，只监听 127.0.0.1；token 由现有 OIDC 客户端获取）
OIDC_USERINFO_URL=https://idp.example.com/userinfo \
OIDC_CLIENT_ID=ui-enterprise OIDC_ROLES_CLAIM=roles \
UI_UPSTREAM_URL=http://127.0.0.1:7788 UI_PROXY_SECRET="$PROXY_SECRET" \
OIDC_LISTEN=127.0.0.1:7789 python3 adapters/oidc/oidc_proxy.py
```

- `/api/metrics`：受保护的 Prometheus 文本指标；
- `/api/audit/export?since=&limit=`：带 sha256 的 journal 导出；
- `/admin`：可写管理面（角色矩阵 checkbox + 用户新增/编辑/删除表单）；`/api/admin/roles`（owner）、`/api/admin/users`（manage，owner 记录仍归 owner）每次变更写 journal；
- 用户表 `.ui/users.json`（`{"users":[{"id","role","disabled","display"}]}`）：不存在时回退 `.ui/rbac.json` 的 `users`；损坏 fail closed；`disabled` 用户一律 403；
- `adapters/oidc/oidc_proxy.py`：校验 Bearer → 调 userinfo → 校验 `sub` → 剥离客户端 `X-UI-*` 后注入身份头转发给 `ui serve`；不做 code flow；
- OIDC 端到端：`python3 tools/oidc_e2e.py` 用本地 mock IdP 串起「userinfo → 代理 → `ui serve --trusted-proxy` → `/api/admin`」，覆盖 401/403/200、伪造头剥离与 `rbac/*` 审计；mock 与真实 IdP 的差距见 [docs/51](docs/51-oidc.md) 的「验证」；
- `adapters/postgres/worker.py`：claim → 真实 `ui run` → heartbeat → done/failed；
- `adapters/runner/runner.py`：workspace-only 挂载、无网络、资源/超时限制。

详见 [docs/41](docs/41-enterprise-m1.md) / [docs/42](docs/42-postgres-adapter.md) /
[docs/44](docs/44-container-runner.md) / [docs/45](docs/45-metrics.md) /
[docs/46](docs/46-audit-export.md) / [docs/47](docs/47-admin.md) /
[docs/51](docs/51-oidc.md)。

## 四个不一样的地方

**1. 日志是执行记录，不是调试输出。** 每行带 `prev`/`hash`，链可以**独立校验**：
`tools/verify_journal.py` 是 60 行 Python，不依赖 Rust 实现，格式只有两条规则。

**2. 信任边界被观测，而不是被声明。** shell 只声明"要执行这条命令"，内部行为声明里没有，
所以内核在它执行前后对比工作区，把实际改动写进日志：

```
$ ui replay
   4 14:05:14 tool/request       shell · ask · 执行命令
   7 14:05:14 tool/end           shell · ok
   8 14:05:14 effect/observed    shell · 实际改动 +1 ~0 -0 · 例 observed.txt
```

**3. 验证材料可以自己跑、自己破坏。**

```
$ bash tools/kit.sh
场景                     预期         实际               结论
1 删改日志             退出 2       py=2 ui=2          BLOCKED
2 截短尾部             py=3 ui=0    py=3 ui=0          REPAIRED
3 并发强杀             链完整/可修复 py=0               REPAIRED
4 符号链接逃逸         拒绝读取     被拒               BLOCKED
5 shell 间接读密钥     Linux 被拒    被拒（Windows 仍 GAP） BLOCKED/GAP
6 插件漏报效果         GAP（拦不住） 写了·观测已入日志     GAP
7 验收失败             退出 3       code=3             BLOCKED
8 shell 写工作区外     被拒         被拒               BLOCKED
```

上表只是一次运行的片段（当前是 12 个场景）；场景数以 `bash tools/kit.sh` 的实际输出为准。
`GAP` 是**现在拦不住**的意思，我们不假装。详见 [docs/22](docs/22-verify-kit.md)。

两行 GAP 的**范围**要读准，别把它们读成"什么都没做"：
场景 5 在 Linux 默认读侧视图下应被隐私遮罩阻断；Windows 或显式关闭读沙箱时仍可能
读到明文，这一半没有 OS 对等边界。日志那一半由落账前的脱敏门兜着——同一条命令的
输出进日志时会是 `[REDACTED:api_key]`，命中隐私清单时整段不进日志、只留字数与指纹。

**4. 知识与记忆是证据，不是黑箱。** 知识卡绑定它描述的那份源码，记忆的每次注入都留痕：

```
$ ui replay
   1 knowledge/use   卡片 mod-pay · path-match:src/pay/x.rs · 15 tok
   2 turn/start      ## 预取的知识卡 … 先锁单后打款。 任务：把退款改成两步确认
   3 memory/used     记忆 m-3f9a1c… · keyword-match:门禁 · 12 tok
```

- 卡片改了源码就不一致：`ui knowledge check` 打印 `STALE` 并退出 2（`--strict` 连"未绑定"也算红）。
- 记忆只有**人**能写（`ui remember`），注入哪条、为什么命中，都进日志；`ui memory check` 校验记忆链。
- 网页端（`ui serve`）同样能看到这些行——它们走同一条 SSE，不是给 CLI 的专属信息。

我们**没有**做向量检索、没有自动生成规范：这两件事都无法被 `verify` 证伪。

## 界面

默认入口 `/` 是用户工作台，`/app` 是三栏工作台；`/advanced` 保留给诊断与实验室。

- 中间：消息、任务树、运行步骤和工具/审批卡片；
- 右侧：真实 HASH CHAIN 审计链、当前步骤与审阅状态；
- 左侧：会话列表、工作区选择、文件树与编辑/查找；
- 顶部：模型 provider、模式、预算、主题、命令面板和 tour；
- 修改后通过「审阅修改」查看 diff，按 hunk 接受或单文件回退；
- 管理面在 `/admin`。

界面设计约束见 [docs/03-frontend.md](docs/03-frontend.md)，当前截图和版本说明见 [docs/80](docs/80-v0.5.12-instrument.md) 与 [docs/84](docs/84-v0.5.14.md)。
## 主要命令

| 命令 | 作用 |
|---|---|
| `ui doctor` | 探测真实环境能力，并打印信任边界 |
| `ui run --task "..."` | 跑一轮任务（`--mock` 可用剧本，无需模型） |
| `ui tui` / `ui serve` | 全屏终端 / 本地网页端 |
| `ui index [--incremental]` | 代码索引 / 增量索引 |
| `ui checkpoint` / `ui diff` | 变更基线 / 文件级 diff |
| `ui review` / `ui revert` | hunk 级接受 / 单文件回退 |
| `ui replay` | 回放日志：快照、计价、决策、副作用、**实际改动** |
| `ui verify` | 校验哈希链与未完成调用 |
| `ui resume` | 对账崩溃打断的副作用 |
| `ui audit --as strict` | 用另一个模式重判历史 |
| `ui team --task "..."` | 拆解 → 并行隔离 → 验收（默认不自动合并） |
| `ui lab pack/verify/table/claim` | 实验包：产物哈希、输入血统、多 seed 对照、结论对账 |
| `ui policy --effect K --target T` | 解释一条效果为什么被放行或拒绝 |
| `ui spill [clean]` | 看/清落在磁盘上的工具输出原文（两个目录、一份保留预算） |
| `ui secrets` | 扫留在 `.ui` 里的明文：日志、两个落盘目录、记忆库 |

其余：`chat` / `workflow` / `apply` / `export` / `skills` / `preview` / `providers` / `sessions` /
`restore` / `checkpoints`。

## 诚实的边界

- **shell 是信任边界，但 Linux 上有沙箱。** 批准一条命令，等于批准它内部的一切行为；
  所以两件事一起做：Linux 默认先建立只读最小根，把系统运行时、工作区与显式白名单
  之外的路径遮住，再用 Landlock 把**写入**限制在工作区与私有 `/tmp`（事前）。
  内核不支持时**命令直接失败**，不会偷偷降级成无沙箱执行（`UI_SANDBOX=0` 可显式关闭）。
- **Windows 上没有文件读写隔离。** 但有 Job Object：进程树由内核强制回收、内存与进程数有上限，
  命令正常结束时也会连同后台子进程一起收掉（`start /b` 留下的孤儿不会活过命令）。
- **插件声明不是强制约束。** `effects: []` 只表示"声称没有副作用"，内核不验证。
- **MCP 同理。** 外部 server 在自己的进程里自主运行。
- **隐私两档管的是日志，不是上下文。** 落账前默认脱敏（`--no-redact` 可关，会留
  `privacy/redact-off` 记录）；`--private PATH` 让命中来源的输出整段不进上下文、不进日志，
  原文落在模型**读不到**的 `.ui/tool-private/`。落盘原文按保留期自动清（`ui spill`）。
  但脱敏是模式匹配、不是 DLP，而且**网页端与 Journal 走同一道脱敏门，不发布模型原文**——见 [SECURITY.md](SECURITY.md)。
- `effect/observed` 只看工作区内、只看元数据；大仓库可 `UI_OBSERVE=0` 关掉。

`ui doctor` 会把上面这段打在输出里，不让它藏在文档里。完整清单见 [SECURITY.md](SECURITY.md)。

**校验能证明"自洽"，不能证明"真实"。** 哈希链挡得住随手改和崩溃撕裂，
但挡不住"改完把后面的哈希重算一遍"——那样会得到另一条合法链（`tools/demo_rewrite_chain.py` 是实证）。
要跨过这条线需要日志之外的对账点（打包时记录头部哈希），这是 v1.1 的待办 V1。

## 验证方式

```bash
bash tools/kit.sh                        # 攻击场景，一张结论表（场景数以输出为准）
python3 tools/verify_journal.py JOURNAL  # 0 完好 / 2 链被改 / 3 尾部残缺
UI_MODEL_CMD="node tools/chat_compat.mjs" bash tools/lab_real.sh   # 真模型 3 seeds 实验链路

bash tools/verify_flake.sh               # 20 次 lab_pack 稳定性循环
python tools/browser_e2e.py --ui out/ui.exe   # 真实浏览器：聊天 + /admin
python3 tools/oidc_e2e.py               # mock IdP → OIDC 代理 → ui serve → /api/admin
bash tools/verify_oidc_e2e.sh           # 同上；缺 out/ui.exe 时先尝试构建，否则明确 SKIP
bash tools/verify_postgres_live.sh       # 真实 Postgres schema/COPY/lease
bash tools/verify_runner_live.sh         # 真实 Docker runner 隔离
bash tools/soak_status.sh /tmp/ui-soak-long-state.json
```

- 格式说明与复跑记录模板：[docs/22-verify-kit.md](docs/22-verify-kit.md)
- 如果你跑出表外的结论，那比表内全部通过更有价值。
- **欢迎用这些材料挑毛病**：这个仓库的主要目的是被验证，不是被夸奖。

## 状态与许可

- **0.5.20**（prerelease；当前主线）· 测试与门禁由 `bash tools/test.sh` / `bash tools/debug.sh` 实跑给出 · CI 在 Linux 与 Windows 交叉编译、Windows 运行时上每推必跑。
- 原型：能运行、有发布包（`bash tools/release.sh` 产出 tar.gz + sha256 并自解压校验）。
  Linux 有读侧最小根（隐私路径遮罩）与 Landlock（写入限制在工作区与 /tmp），Windows 有 Job Object（进程树/内存/进程数上限），
  但 **Windows 没有文件读写隔离**；整体尚未经过第三方评审。
- 版本演进见 [CHANGELOG.md](CHANGELOG.md)；设计笔记在 [docs/](docs/)。
- 许可证：Apache-2.0。
