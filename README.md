# ui

[![ci](https://github.com/ProMetaDev/ui-harness/actions/workflows/ci.yml/badge.svg)](https://github.com/ProMetaDev/ui-harness/actions/workflows/ci.yml)

**把 agent 的每一步变成可审计的执行记录**：可校验、可回放、可崩溃对账。
Rust 内核，零第三方依赖；网页端、背景板、字体全部随单二进制走，不依赖 CDN。

---

> **当前版本 0.5.13：第三轮评审修复与审计栏。**
> 0.4.0 新增 `ui run --require-write`，并收紧了编辑闭环与评测口径；
> 0.4.1 修复 `grep(path=<单个文件>)` 命中被静默丢弃的缺陷（见 [docs/61](docs/61-v0.4.1.md)）。
> 0.4.2 修复 `ui run --help` / `ui verify --help` 被当成真实调用的问题（见 [docs/62](docs/62-v0.4.2.md)）。
> 0.5.0 将 `/` 切换到用户工作台，旧控制台保留在 `/advanced`（见 [docs/64](docs/64-v0.5.0.md)）。
> 0.5.1 新增 `ui setup` 首次使用向导，并把 `tools/chat_compat.mjs` 打进发布包（见 [docs/65](docs/65-first-run.md)）。
> 0.5.2 工具可按轮启用/禁用；`/api/runconfig` 同时支持 `maxSteps` 与 `tools`。
> 0.5.3 `/app` 可按轮选择 provider；fusion 新增 reviewer、一次重规划和协议失败后的 planner 接管；修复 planner 用量重复计数（见 [docs/68](docs/68-v0.5.3.md)）。
> 0.5.4 记录页支持事件回放（前进/后退/自动播放），无需进入高级界面。
> 0.5.5 fusion 增加 planner token 上限 `UI_FUSION_MAX_PLANNER_TOKENS`（见 [docs/70](docs/70-v0.5.5.md)）。
> 0.5.6 `/app` 参数栏新增“必须写入”开关，按轮启用 `require_write`（见 [docs/71](docs/71-v0.5.6.md)）。
> 0.5.7 左侧会话列表支持搜索，默认每页 20 条，可加载更多（见 [docs/72](docs/72-v0.5.7.md)）；
> fusion planner 预算改为调用前检查（见 [docs/73](docs/73-fusion-budget-precheck.md)）。
> 0.5.8 补充 `/app` 浏览器 e2e，修正发布文档元数据，启动稳定性 soak（见 [docs/74](docs/74-v0.5.8.md)）。
> 0.5.9 会话列表支持归档：日志移入 `.ui/archive/sessions`，不物理删除（见 [docs/75](docs/75-v0.5.9.md)）。
> 0.5.10 Agent 写 `run/plan` 与 `run/step`；RunView 优先使用这些事件，`source=events`（见 [docs/76](docs/76-v0.5.10.md)）；
> 项目按钮可在新标签页启动另一个 workspace 的独立服务（见 [docs/77](docs/77-v0.5.10-project-picker.md)）。
> 0.5.11 工作区卡片可点击、任务区“＋”真正新建会话、移除静态 `/ main` 误导（见 [docs/78](docs/78-v0.5.11.md)）。
> 0.5.12 新建会话与归档改用产品内弹窗，移除浏览器原生 prompt/confirm（见 [docs/79](docs/79-v0.5.12.md)）；
> 一个高级工作台：Atelier Instrument 视觉、恢复 splash/UU/主题/命令面板/tour/预算条、VS Code 式文件树与编辑/查找/minimap、工具后端分类、工作区选择器、任务树和文件保存（见 [docs/80](docs/80-v0.5.12-instrument.md)）。
> 0.5.13 落实第三轮评审 P0/P1、增加项目范围限制和右侧审计链/动效（见 [docs/81](docs/81-v0.5.13.md)）。
> 最近公开 tag：`v0.5.13`。
> 我们**撤回了此前的 `v1.0.x` tag**：一个还没过外部评审、没有真实用户、没有多仓库评测的版本，
> 用 1.0 是给用户错误信号。1.0 准入条件见 [docs/34](docs/34-versioning.md)。

## 当前状态（2026-12-18）

- **0.5.13**：第三轮评审 P0/P1 修复；项目选择器 token/范围/子进程约束、结构化 provider 启动、
  内核提示词解耦、会话切换与 runconfig 基线、revert intent、归档检查、OIDC 校验；
  右侧审计链与动效。见 [docs/81](docs/81-v0.5.13.md)。
- **0.5.12**：一个高级工作台；恢复旧版 splash/UU/主题/命令面板/tour/预算条，加入
  Atelier Instrument 视觉、VS Code 式文件树/编辑/查找/minimap、工具后端分类、
  工作区选择器、任务树和文件保存。见 [docs/80](docs/80-v0.5.12-instrument.md)。
- **0.5.11**：工作区卡片可点击，任务区“＋”会真正新建会话，顶部导航状态同步，
  静态 `/ main` 文案已移除。见 [docs/78](docs/78-v0.5.11.md)。
- **0.5.10**：Agent 每个 turn 写 `run/plan`，每个模型步写 `run/step`；
  `/api/runview` 优先读取这些事件并返回 `source=events`；项目按钮可在新标签页
  启动另一个 workspace 的独立服务。
- **0.5.9**：会话列表支持归档；日志移动到 `.ui/archive/sessions`，
  不物理删除；当前会话、`default` 和非法名不可归档。
- **0.5.8**：`/app` 浏览器 e2e 覆盖工具切换、写入验收、会话搜索与记录页；
  README/状态文档元数据修正；24h soak 在发布后触发。
- **0.5.7**：左侧会话列表支持名称搜索，默认显示 20 条，剩余可“显示更多”；
  fusion planner 预算改为调用前检查，避免任务完成后才误报超限。
- **0.5.6**：`/app` 参数栏“必须写入”按轮设置 `require_write`；
  `POST /api/runconfig` 支持 `requireWrite`，没有成功写入的修改任务判失败。
- **0.5.5**：`UI_FUSION_MAX_PLANNER_TOKENS` 限制 fusion planner/接管总
  token；超出后立即失败，避免失败恢复成本失控。见 [docs/70](docs/70-v0.5.5.md)。
- **0.5.4**：记录页新增事件回放：上一步/下一步/自动播放，直接使用当前会话
  事件，不新增存储格式。见 [docs/69](docs/69-v0.5.4.md)。
- **0.5.3**：`/app` 模型下拉按轮切换 `.ui/providers.json` 中的 provider；
  fusion 增加可选 reviewer、一次重规划、协议失败后的 planner 接管；
  修复 planner 用量重复计入 `usageByRole`。见 [docs/68](docs/68-v0.5.3.md)。
- **0.5.2**：`/app` 左侧工具按钮按轮启用/禁用；`POST /api/runconfig`
  同时支持 `maxSteps` 和 `tools`；工具从启动基线恢复，插件/MCP 不丢失。
- **0.5.1**：`ui setup --workspace .` 首次使用向导；`ui serve` 自动使用
  `.ui/providers.json` 的默认 provider；发布包自带 `tools/chat_compat.mjs`；
  `ui setup` 的密钥配置文件权限为 0600。见 [docs/65](docs/65-first-run.md)。
- **0.5.0**：`/` 默认进入用户工作台，旧控制台保留 `/advanced`；
  Ledger 视觉、逐 hunk 审阅、记录页、RunView、按轮最大步数、实验性 `--fusion`。
  见 [docs/64](docs/64-v0.5.0.md)。
- **0.4.2**：`ui run --help` / `ui verify --help` 不再被当成真实调用；
  新增 `subcommand_help_does_not_execute` 回归；CI + 单测足够，不需要 24h soak。
  见 [docs/62](docs/62-v0.4.2.md)。
- **0.4.1 hotfix（release/v0.4.0）**：修复单文件 `grep` 命中被静默丢弃；
  新增 `grep_single_file_returns_match` 回归；`tools/test.sh` 全绿。
  **24h soak 已通过**：8489 轮、0 失败、journal 链完整，见
  [bench/results/2026-12-12-soak-041.md](bench/results/2026-12-12-soak-041.md)。
  见 [docs/61](docs/61-v0.4.1.md)。
- **0.4.0（release/v0.4.0）**：`--require-write` 拒绝零写完成；核心 prompt 1–11
  覆盖签名/标记、回答格式、未定义符号、临时文件、cfg 门控与边界处理；
  benchmark 支持任务级 `max_steps`/`max_tokens`、额外文件判定与任务级证据归档。
  10 仓库 × 40 modify 三次单跑为 **38/40、37/40、40/40**；最终单次
  `taskVerify=40/40`、`changed=40/40`，证据见
  [bench/results/2026-12-04-40of40.md](bench/results/2026-12-04-40of40.md)。
  release 分支 CI（linux/windows/windows-runtime）已全绿；24h soak 尚在进行。
- **可审计 Skill**：`skills/auditable-change` 生成 manifest/journal/diff/verify/replay/SHA256SUMS，
  `verify-bundle.sh` 校验 checksums + journal 链；见 [docs/60](docs/60-auditable-change-skill.md)。
- **本地单用户**：可用；审阅、回滚、索引、审计、浏览器 e2e 都有回归。
- **0.3.0（已打 tag `v0.3.0` → `eea034d`）**：checkpoint GC（保留窗口 + 未引用 blob 清理）、
  review 事务化（先写 intent 再改文件；`ui review --pending/--reconcile` 对账崩溃遗留）、
  审计签名/锚定与本地 WORM 风格存储、OIDC/RBAC/可写管理台，以及 metrics/Postgres/容器 runner 等可选 L2 已落地。
  0.3.0 基线二进制已跑通 **24h soak**（8580 轮，0 失败，见 [docs/48](docs/48-soak.md)）；RC 安全修复收口后已从干净提交 `ff19617` 重新冻结最终 v4 RC（SHA-256 `e5140d82…051607`），累计活跃 24h soak 已通过（8470 轮，0 失败）。真实 Qwen3 的 10 仓库 × 120 任务评测已完成：83 成功 / 37 失败（只读 79/80，修改 4/40），详见 [docs/10](docs/10-bench.md)。
- **企业单租户**：M1 受信代理/RBAC 已落地最小闭环；M6 角色矩阵/用户映射与审计 API 已接入，`/admin` 提供可写的角色矩阵与用户表单，本地用户表 `.ui/users.json` 是唯一事实；OIDC userinfo 适配层在 `adapters/oidc/`；Postgres/runner/metrics/audit/admin 是可选 L2。
- **未完成**：OIDC authorization code flow（token 仍由现有 OIDC 客户端获取）、真实付费 provider 长跑、S3 Object Lock；
  最终 v4 RC 的累计活跃 24h soak 与正式 120 任务评测均已完成，`v0.3.0` tag 已推送到 `eea034d`；
  4 个 soak 脚本的公共层待抽（见 [tools/README](tools/README.md)）。
- 门禁：`tools/debug.sh` 共 **58 项**（构建 + 端到端 + 攻击场景 + 跨平台）；通过数以实际输出为准，当前数字快照见 [docs/23](docs/23-status.md)。

企业单租户的长期路线、Phase 0 架构和运维 runbook 在
[docs/35](docs/35-enterprise-roadmap.md) / [docs/36](docs/36-enterprise-phase0.md) /
[docs/37](docs/37-enterprise-runbook.md)。这些是**目标设计**，不是已交付的企业能力；
门禁只验证设计契约齐全，不把文档当成实现。

独立性约束见 [docs/38](docs/38-independence.md)：核心保持 Rust std-only，
不引入 Cursor/VS Code/云端/npm/CDN 依赖；企业能力只能作为可选 adapter。

变更审阅地基（checkpoint/diff/review/restore）见 [docs/39](docs/39-checkpoint-diff.md)。

零依赖代码索引见 [docs/40](docs/40-code-index.md)；企业 M1 身份边界见
[docs/41](docs/41-enterprise-m1.md)；Postgres L2 adapter 见 [docs/42](docs/42-postgres-adapter.md)；
真实浏览器 e2e 见 [docs/43](docs/43-browser-e2e.md)；M3 容器 runner 见
[docs/44](docs/44-container-runner.md)；可观测性见 [docs/45](docs/45-metrics.md)；
审计导出见 [docs/46](docs/46-audit-export.md)；非对称签名与锚定链（可选 L2）见 [docs/49](docs/49-audit-sign.md)；本地 WORM 风格审计存储（可选 L2，不是 S3 Object Lock）见 [docs/52](docs/52-worm.md)；管理面见 [docs/47](docs/47-admin.md)；OIDC userinfo 适配层见 [docs/51](docs/51-oidc.md)；长跑与状态检查见 [docs/48](docs/48-soak.md)；真实 provider 长跑（有成本、默认 SKIP）见 [docs/50](docs/50-real-soak.md)；付费 provider 长跑包装器（四道闸、默认 SKIP）见 [docs/53](docs/53-paid-soak.md)；端到端导出→签名→锚定→WORM 管线见 [docs/54](docs/54-audit-worm-pipeline.md)；真实付费 provider 的固定 1 轮 smoke（默认 SKIP、预算 0.01 美元）见 [docs/55](docs/55-paid-smoke.md)。近期工作记录见 [WORKLOG.md](WORKLOG.md)。真实多仓库评测框架与正式 10 仓库 × 120 任务运行状态见 [docs/56](docs/56-real-repos.md)。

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

Linux x86_64 发布包：

```bash
sha256sum -c SHA256SUMS
tar -xzf ui-<version>-linux-x86_64.tar.gz
cd ui-<version>-linux-x86_64
./ui --version
./ui doctor
```

从源码：

```bash
cargo build --release -p ui-cli
```

完整说明：[docs/63-install.md](docs/63-install.md)

## 首次使用

```bash
cd your-project
ui setup --workspace .
ui serve --workspace .
```

`ui setup` 会生成 `.ui/providers.json`，之后不需要再记 `UI_MODEL_CMD`。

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
ui 0.5.0 (commit a58a3a1, built 2026-12-15)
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

终端（`ui tui`）与网页（`ui serve`）共用同一套状态：同一个内核、同一份日志、同一套策略。

网页的聊天流有**离线**校验：`tools/check_chat_stream.mjs` 用假 DOM + 假 EventSource
跑一遍 `chat.html` 的脚本，断言气泡合并、turn 状态、草稿保留与转义（不需要浏览器/网络）。

![网页端 · 对话与 step trace](docs/images/chat.png)

网页端不是“聊天页加几个侧栏”，而是四个工作台：

| 对话 / step trace | 工作区 |
|---|---|
| 日志、决策、审批、`+41ms` 耗时、遥测状态栏 | 文件树 + 只读预览 + 行号 + 复制/换行 |
| ![对话](docs/images/chat.png) | ![工作区](docs/images/workspace.png) |

| 能力矩阵 | 实验室 |
|---|---|
| 文件 / 执行 / 外部 / 状态 / 元五组，effect + 审批门 + 搜索 | 实验包、报告、空/错/加载三态 |
| ![能力](docs/images/capabilities.png) | ![实验室](docs/images/lab.png) |

首开有 3 步教练，工作区 / 能力 / 实验室各有一次性上下文提示；`?` 或 `⋯ → 重新看引导` 可重开。
另有可写的 [`/admin`](docs/47-admin.md) 管理面（角色矩阵 + 用户表单），以及顶部「变更」审阅面板（diff/hunk/回退）。

![首开引导](docs/images/onboarding.png)

设计约束（配色、树结构、动效、背景板）在 [docs/03-frontend.md](docs/03-frontend.md)；
文档安全编辑 skill 在 [demo/skills/doc-safe-edit/SKILL.md](demo/skills/doc-safe-edit/SKILL.md)，
Word 专用方案与脚本在 [demo/skills/docx-safe-edit/SKILL.md](demo/skills/docx-safe-edit/SKILL.md)，
技术调研在 [docs/56-doc-safe-edit-skill.md](docs/56-doc-safe-edit-skill.md) / [docs/57-docx-safe-edit.md](docs/57-docx-safe-edit.md)；
实验室血缘 DAG 的独立原型在 [design/lab-lineage.html](design/lab-lineage.html)，目前是静态样例，未接生产数据：

![实验室血缘原型](docs/images/lineage.png)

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
  但脱敏是模式匹配、不是 DLP，而且**网页端看到的是原文**——见 [SECURITY.md](SECURITY.md)。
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

- **0.3.0**（tag `v0.3.0` → `eea034d`，2026-12-01；CHANGELOG 已按 tag 生成该版本段）· 测试与门禁由 `bash tools/test.sh` / `bash tools/debug.sh` 实跑给出 · CI 在 Linux 与 Windows 交叉编译上每推必跑。
- 原型：能运行、有发布包（`bash tools/release.sh` 产出 tar.gz + sha256 并自解压校验）。
  Linux 有读侧最小根（隐私路径遮罩）与 Landlock（写入限制在工作区与 /tmp），Windows 有 Job Object（进程树/内存/进程数上限），
  但 **Windows 没有文件读写隔离**；整体尚未经过第三方评审。
- 版本演进见 [CHANGELOG.md](CHANGELOG.md)；设计笔记在 [docs/](docs/)。
- 许可证：Apache-2.0。
