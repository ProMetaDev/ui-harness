# Worklog

## 2026-12-13 · 0.4.2 CLI 子命令帮助

- `ui run --help` / `ui verify --help` 不再被当成真实调用；
- `ui --help <cmd>` 显示全局帮助，不误执行；
- 新增 `run/verify/export/review/index/skills` 帮助；
- 回归：`subcommand_help_does_not_execute`、
  `global_help_before_command_shows_help`；
- CLI 分派改动不涉及 journal/sandbox/并发，不需要 24h soak。

## 2026-12-11 · 0.4.1 grep 单文件 hotfix

- 修复 `grep(path=<单个文件>)` 命中被静默丢弃：GNU grep 单文件默认输出
  `5:...`（无文件名），`grep_line_is_hidden` fail-closed 把整行丢掉；
  现在强制 `-H` 输出 `README.md:5:...`。
- `literal_search` 的 fallback 支持单文件；单文件 `Permission denied`
  不再折成“无匹配”。
- 新增 `grep_single_file_returns_match` 回归；`tools/test.sh` 全绿。
- 0.4.0 的 soak 二进制不含此修复；0.4.1 已用 GitHub Actions 分 5 段
  跑完 24h active soak：8489 轮、0 失败、journal 33956 事件、链完整
  （run 48692911093，见 `bench/results/2026-12-12-soak-041.md`）。

## 2026-12-05 · 0.4.0 编辑闭环与可审计 Skill

- `ui run --require-write`：修改类任务零成功写入时以 `write_required` 结束、退出非零；
  只对修改任务生效，读-only/chat/TUI/worker 默认行为不变。
- 核心 prompt 1–11：最终回答复述函数名/签名；签名与标记逐字符一致；
  只用已有导入/标准库符号；只改任务要求文件；标记区间自包含；严格边界；
  不给任务函数加 cfg/feature 门控。
- benchmark 支持任务级 `max_steps` / `max_tokens`、额外文件判定、
  `require_write` 自动接线、任务级证据归档与校验和。
- 真实 10 仓库 × 40 modify：三次完整单跑 38/40、37/40、**40/40**；
  最终次 `taskVerify=40/40`、`changed=40/40`；证据见
  `bench/results/2026-12-04-40of40.md`。
- `auditable-change` Skill MVP：`skills/auditable-change/`、审计 bundle
  （manifest/journal/diff/verify/replay/SHA256SUMS）、`verify-bundle.sh`、
  mock smoke test；真实 0.4.0 二进制跑通 `sha256sum -c` 与 `ui verify`。
- 0.4.0 release 分支门禁：cargo test 506 项、docs 86/86、independence、bench 30/30；
  24h soak 已启动（`/home/fairy/ui-soak-v040-state.json`），尚未跑满。
- 主 worktree 的 UI 未提交改动与 0.3.0 证据文档未混入 release 分支；tag 等 soak/CI 完成。

## 2026-12-01 · 最终 v4 RC 验收完成，证据归档无缺口

- 最终 v4 RC（`ff19617`，SHA-256
  `e5140d8240f2b51efadc1c4d73b1359f2aa92b536f3e65379f78d3fff0051607`）的累计活跃
  24h soak `phase=passed`：8470 轮、0 失败/0 超时、86407 活跃秒；Journal 33880 事件，
  哈希链完整，无未完成 turn/tool 调用，无残留进程。
- 期间多次关机与断点续跑，停机时间未计入；v2/v3 RC 因后续安全修复作废，本次验收只认 v4。
- 正式 10 仓库 × 120 任务真实 Qwen3 评测已完成：83 成功 / 37 失败（只读 79/80、
  修改 4/40），数字此前已归档，本次与 soak 一并收敛进最终证据。
- `archive_final_evidence_v4.py` 重新生成 `evidence.json`、`state.snapshot.json` 与
  `SHA256SUMS`：`knownGaps=[]`，全部校验和通过；`capturedAt=2026-12-01T02:12:50Z`。
- 同步 README、docs/23、docs/34、docs/48 与本次记录；生产前端三份双皮肤改动仍留在工作区，
  没有混入发布提交。
- 用户确认后发布：文档提交 `eea034d` 推送 main，CI run 154 `passing`；`tools/tag.sh` 校验
  tag SHA == 远端 main 后创建并推送 `v0.3.0 → eea034d`；随后 `tools/changelog.sh` 补出
  0.3.0 段（19 个版本段），`tools/status_doc.sh` 重刷 docs/23 硬指标（484 测试 / 57 门禁）。

## 2026-11-29 · 内核哈希元数据脱敏泄漏收口

- 独立复核发现同一 completion-and-clear 泄漏类仍存在于根层 `sha256`（`fs/read`、
  private `tool/output`）、合法 64 位十六进制 `source_sha`（知识卡绑定）与 checkpoint
  `entries[].sha256`：随机以 `a` 开头时会消费已发布前缀并清空状态，后续真实凭据尾部可明文外发。
- 根层合法 `sha256` / `source_sha` 与 checkpoint 根 `entries` 数组直接对象元素里的合法
  `sha256` 改为只做静态检测；不穿透额外数组层。entry 的 `path`、畸形 `source_sha`、模型可控
  `args` 里的同名 `entries` / `sha256` 仍走跨事件门；普通 JSON 门与工具输出门共用根层判定。
- 新增 7 条确定性回归；修复前根字段、checkpoint、`source_sha`、额外数组层与工具输出入口
  均按预期失败，嵌套模型字段守卫通过。WSL Rust 1.100.0 全量测试 269 passed / 0 failed /
  1 ignored；文档 79/79；密钥扫描通过；原 Hub 泄漏回归 200/200。
- **v3 最终 RC 作废**（SHA-256 `cfe2f668b172de9f4fda22d794295ff91c8e44e6bfc55dfde26f1ccf47957a5d`）：
  不启动 soak/benchmark、不创建 tag；需从修复后的干净提交重冻 v4 并重新验收。
- v4 已从干净提交 `ff19617` 重冻：SHA-256
  `e5140d8240f2b51efadc1c4d73b1359f2aa92b536f3e65379f78d3fff0051607`；累计活跃 24h soak
  与真实 Qwen3 的正式 10 仓库 × 120 任务评测均已启动，两项完成前不创建 `v0.3.0` tag。

## 2026-11-29 · 正式 120 任务评测完成，24h soak 继续

- 最终 v4 RC 的真实 Qwen3 评测完成：10 仓库、120/120 任务，83 成功 / 37 失败，
  2,496,615 tokens、523 次工具调用；整体成功率 69.2%。
- 分层结果为只读 79/80（98.8%）、修改 4/40（10.0%）。37 个失败中 28 个没有代码变化、
  8 个有改动但任务验证失败、1 个生成语法错误代码；其中 3 个 run 以 `step_budget` 结束。
- 120 个索引全部成功、120 条 Journal 校验链全部完整，没有超时或自动重试。
  失败按任务结果如实保留，不视为 harness 崩溃，也不把整体成功率写成模型通用能力。
- `aggregate.json`、`progress.json`、`SHA256SUMS.json` 与 RC `evidence.json` 已刷新。
  最终 v4 RC 累计活跃 24h soak 仍在运行，未通过前不创建 `v0.3.0` tag。

## 2026-11-28 · Linux CI 快照元数据脱敏泄漏修复

- Linux CI 的 `hub_publishes_only_journal_safe_content_after_an_external_writer` 不是抖动：
  200 次直跑在第 29 次复现；随机 16 位 `snapshotId` 以 `a` 开头时与已发布的 `AKI`
  拼成 19 字符候选，下一段 `core` 再把它补成 AWS 形状并清空前缀，后续 model 尾部
  以明文进入 Journal/Hub。
- `snapshotId` 与根层 `sections` 元数据改为只做静态检测，不再进入跨事件流；嵌套
  `args` 里的同名 `sections` 仍走流式门，并加确定性回归钉住。
- WSL Rust 1.100.0 全量测试 262 passed / 0 failed / 1 ignored；文档 79/79；门禁 57/57。
- **v2 最终 RC 作废**（SHA-256 `08d1f6d42d498e1ce89c62195815386b15c5346de63024bdd273612576708436`）：
  其 Linux CI 红，不能用于发布验收；在修复后的 v3 跑完 24h soak 与正式 120 任务前
  不创建 `v0.3.0` tag。

## 2026-11-28 · 0.3.0 最终 RC 审批卡 P1 收口与验收重启

- 审批卡参数改为复用 `tool/request` 的 Journal 安全副本，`approval/requested` 不再重复写 args；
  政策决策提示也改用安全字段，新增真实 dispatch 跨字段 PEM 回归。
- 独立复核：未发现 P0，原审批卡 P1 已关闭；既有 P2（`tool/start` 重复 args、批准执行/resume 语义）
  已写入安全文档与 v1 限制清单。
- WSL Rust 1.100.0：475 passed / 0 failed / 1 ignored；门禁 57/57；文档 79/79；密钥扫描通过。
- 重新冻结最终 v2 Linux RC：SHA-256 `08d1f6d42d498e1ce89c62195815386b15c5346de63024bdd273612576708436`。
- 已启动该二进制的累计活跃 24h soak，以及真实 Qwen3 的正式 10 仓库 × 120 任务评测；
  两项仍在运行，未提前宣称最终验收通过。

## 2026-11-27 · UI 与看板娘局部体验收口

- 导航按钮同步 `aria-current="page"`，当前视图对辅助技术可感知；
- UU 状态改为读取真实审批/运行状态，等待审批时不再被 `busy=false` 覆盖成 idle；
- 右栏预算条改用 `/api/ready` 与 `/api/meta` 的真实预算，修复 `--no-splash` 下永远为 0；
- 变更审阅弹窗补齐打开聚焦、Tab 焦点循环、Escape/关闭后焦点恢复；
- 清理一批已删除 DOM 节点的失效引用，静态 ID 审计无重复、无缺失；
- `tools/browser_e2e.py` 增加弹窗焦点、预算条与 UU 审批状态回归；
- WSL Linux release 构建、离线前端 9 项、真实浏览器 CDP 回归通过；控制台无错误。

## 2026-11-27 · Linux 读侧最小根与隐私路径遮罩

- 新增 `readjail`：user/mount namespace + chroot，只绑定系统运行时、工作区与显式白名单；
- 工作区隐私/敏感路径与声明的绝对隐私路径用不可读空目录/文件遮住，失败关闭；
- 不挂 procfs，清除 capability，并用 seccomp 禁止重新挂载/卸载、chroot 与 namespace 逃逸；
- `/tmp` 为独立 tmpfs，`/dev` 仅暴露必要设备；merged-/usr 与 WSL recursive bind 已适配；
- shell、插件、MCP、grep 共用读侧入口；绝对外部程序与 MCP 脚本目录自动加入只读白名单；
- 新增集成测试覆盖普通工作、隐私/工作区外读取、`/proc/self/root`、写入与重新挂载；
- 验收脚本按层拆分：隐私/观测实验显式关闭 OS 沙箱以验证策略层，插件入口移出受保护 `.ui`；
- SECURITY、README、docs/02/07/22/23/31/32 同步 OS 边界与残余风险。

## 2026-11-27 · skill 自动发现与加载读取保护

- `Catalog::discover` 只从 `skills/` 发现，不再把 `.ui/skills/` 当隐式根；
- 目录与 `SKILL.md` 复用 `protected::is_sensitive_or_private`，覆盖隐私目录、自定义清单与敏感名；
- canonicalize 后的真实文件必须留在 canonicalize 后的 `skills/` 内，软链不能越界；
- 新增 `.ui`、隐私/敏感目录、自定义隐私路径与 Unix 软链越界回归；
- SECURITY、docs/02、docs/23 同步能力边界。

## 2026-11-27 · 格式去噪与干净检出 CI 收口

- 将 `cargo fmt --all` 造成的 47 个纯格式化 Rust 文件恢复到 HEAD 内容，只保留 4 个功能文件的实质差异；
- 恢复被误删但仍被验收与真实模型脚本引用的 `tools/_node.sh`；
- 同步去噪后的文档行号锚点，`tools/verify_docs.sh` 保持 79/79；
- 在包含当前工作树差异的临时干净克隆中运行完整 `tools/ci.sh`：测试全绿、门禁 57/57；
- 本地 WSL 缺 node 与 mingw，CI 前置检查明确报告覆盖缺口，未伪报完整依赖。

## 2026-11-27 · Phase 1-B 读隐私路径纳入效果与审批

- shell 命令串命中隐私清单时新增 `read.private` 效果，默认策略为 ask；
- 复用 `mentioned_in_under`，避免工作区父目录名含 `secrets` 时误伤普通文件；
- 无审批通道时调用不会进入工具执行；一次/会话审批仍沿用既有作用域；
- 执行后额外写 `effect/observed`：`source=command-string`、`approval-only`、
  `provesRead=false`，明确只仲裁执行、不证明实际读取；
- `ui doctor`、SECURITY、docs/02/07/22/23/31 同步边界；
- 新增策略、命令串效果、审批放行与无通道拒绝回归；**未实现内核读隔离**。

## 2026-11-27 · 评测判定与证据归档收口

- 修改类任务声明 `changed` / `changed_any` 时必须提供 `verify`，入口直接拒绝不可验证的修改任务；
- `expect.no_extra_changes` 补齐正例、`changed_any` 组合与无允许列表边界自测；
- 报告新增 repos/tasks 输入 SHA-256、主机指纹、模型标签与 attempts 上限；
- 新增 `run-manifest.json`，记录 report.json/report.md 与输入文件指纹；
- token 汇总改为包含所有 retry attempt，dry-run 的 attempts/tokens 明确为 0；
- 文档区分“正式 10×12 未跑”与“已有 5 个只读 pilot + 3 个 Flask 修改任务”；
- 按新口径回判历史 c03：因 `pytest_out.txt` 应失败，三个修改任务严格最终成功 2/3；
- 早期 pilot/change 只有叙述性 Markdown，原始报告未归档；后续运行必须保存报告与清单。

## 2026-11-27 · 评审残余 / 文档 / 真实仓库评测框架

- `feat/review-residual` / `e47de8d`：
  - 管理面写锁内二次鉴权，关闭降权后的 TOCTOU 窗口；
  - `lab_shell_invocation` 纯构造器 + Linux 单测，Windows `cmd /C` 分支；
  - Postgres worker README 同步；
  - 硬链接同 inode 别名明确为残余风险（未做全盘 inode 扫描）。
- `feat/docs-cleanup` / `17a74e8`：
  - docs/32 与 docs/33 重号文档重命名为 56/57，更新引用；
  - 重写 `tools/status_doc.sh`，docs/23 状态可幂等重生成。
- `feat/real-repo-bench` / `e885659`：
  - `tools/bench_repos.py`、`verify_bench_repos.sh`、`make_bench_fixtures.sh`；
  - 10 个真实仓库候选 + 12 任务模板；
  - 合成 fixture 的 dry-run/index/越界/provider 隔离 20 项通过；
  - **没有任何真实仓库结果**；路径仍是 `REPLACE_ME`。
- 最终门禁：`tools/debug.sh` 57/57；docs 79/79；独立性 PASS；scan PASS；
  docs/23 更新为 402 tests / 57 gates / 60 docs。

## 2026-11-27 · 0.3.0 基线 24h soak 通过

- `phase=passed`，rounds=8580，0 失败/0 超时，journal 链完整。
- active≈24h；期间关机一次，断点续跑，停机时间未计入。
- journal 34320 事件；RSS median 4540KB / max 4812KB；fd 5–8。
- **边界**：跑的是 P0/P1/P2 修复前的二进制；最终发布版仍需重跑 24h。

## 2026-11-26 · 二轮评审 P1/P2 并行收口

- `feat/protected-search` / `f92d3c6`：grep / literal_search / fs_search / tree
  与写入口统一过滤敏感名；grep 结果行按所有候选路径 fail closed。
- `feat/admin-consistency` / `28006f5`：管理面专用写锁；intent → persist →
  final audit；owner 不变量；lab report/run、token 常量比较、viewer metrics。
- `feat/worker-hardening` / `fe3b3ba`：claim JSON、session/workspace registry、
  workspace lease、lease_lost 终止、psql stdin 批量同步；live 6.2MB 事件通过。
- `feat/p2-cleanup` / `160dbf2`：BOOL_FLAGS 补 6 项；`checkpoint` 因双语义保留
  为例外并加防遗漏测试；WORM `--now` 仅 `UI_WORM_TEST_CLOCK=1`；乱码注释、
  README/CHANGELOG/docs 同步。
- 集成：`tools/debug.sh` 57/57；Rust 全量；Postgres live/worker；runner live；
  OIDC e2e 20；WORM 38；audit→WORM 33。
- 24h soak 未受代码合并影响，继续跑；但仍是旧二进制证据，最终版需重跑。

残余（不假装完成）：

- 硬链接别名仍无法按路径识别；
- `checkpoint` 严格 BOOL_FLAGS 需要 command-aware 解析；
- docs 32/33 重号未改名；
- 4 个 soak 脚本未合并公共层；
- 真实 IdP/付费 provider/S3 Object Lock/24h 最终版未完成。

## 2026-11-26 · 二轮评审 P0 并行修复

按老师评审表 2 的三条 P0 并行，各自 worktree，互不抢文件：

- N-P0-1 `feat/protected-read` / `fb351ba`：
  - `is_allowed_read` 增加真实路径 canonicalize，软链不能借 `.ui/tool-output/` 例外；
  - `.env*`/私钥/证书名接入 fs_read、`/api/file`、`/api/tree`；
  - 回归：软链到 secrets/工作区外、敏感名别名均拒绝。
- N-P0-2 `feat/runner-hardening` / `4b75373`：
  - 容器匿名卷遮蔽 `secrets/.ui/.git`，根 `.env` bind `/dev/null`；
  - 拒绝负数/缺失 Content-Length、chunked；执行期 8MiB 输出上限；
  - live 测试新增 mask/body-validation/output-cap。
- N-P0-3 `feat/oidc-hardening` / `d7728db`：
  - aud 默认 strict；`OIDC_IDENTITY=sub|email`，email 需 `email_verified`；
  - SSE 独立超时；非回环强制 HTTPS；Host 统一小写；
  - 27 项单测 + 20 项 OIDC e2e 通过。

集成后：

- `tools/debug.sh` **57 passed / 0 failed**；
- Rust 全量通过（一次 `lab_claims` 偶发失败，单跑与连续 3 次全量通过）；
- `verify_runner_live.sh`：mask/body-validation/output-cap 通过；
- `verify_secrets_isolation.sh`：6/6 BLOCKED；
- OIDC 单测 27、e2e 20；
- 24h soak 未受合并影响，仍在跑。

残余：

- `grep`/`fs_search` 输出与 `fs_edit` 尚未按敏感名过滤；
- N-P1-1 管理面审计顺序/写锁、N-P1-2 Worker session/lease、N-P1-3 Web 细节、P2 未做。

## 2026-11-24 · 版本 0.3.0 + soak 断点续跑

- 版本号 `0.2.2 → 0.3.0`，未打 tag；tag 等 24h 与真实外部验证后。
- `tools/soak_long.sh` 支持 `UI_SOAK_RESUME=1`：
  - 保留 workspace/journal/轮次；
  - 停机时间不计入已跑时间，只补剩余活跃时长；
  - Ctrl-C/TERM 记 `phase=interrupted`，可直接续；
  - `phase=failed` 默认拒绝续，需 `UI_SOAK_RESUME_FAILED=1`；
  - 二进制路径变化拒绝续跑。
- 实测：10s soak 中断后从 round=4 续到 round=7，`phase=passed`。

## 2026-11-24 · 第三轮并行：OIDC e2e / 导出到 WORM / 付费 smoke

- OIDC e2e（`1534b14` + wrapper `38e95a2`）：mock IdP → oidc_proxy → ui serve →
  `/api/admin` + 浏览器 `/admin`；20 项通过，含伪造头剥离、401/403、审计、
  日志不含 token/代理密钥。
- 导出到 WORM（`1c96476`）：`audit_export_to_worm.py` 串起
  export → OpenSSH 签名 → anchor → WORM put → verify；33 checks。
- 付费 smoke（`31f8439`）：`soak_paid_smoke.sh` 固定 1 轮、四道闸、预算
  0.01 美元、`smoke-report.json`；scripted e2e 通过，真实付费 provider 未实跑。
- 集成验证：`tools/debug.sh` **57 passed / 0 failed**；docs 79/79；
  独立性 PASS；scan_secrets PASS。

## 2026-11-24 · 第二轮并行：可写管理台 / WORM / 付费长跑

- M6（`6b1d3ae`）：`.ui/users.json` 用户存储（禁用用户全路径 403、fallback
  `.ui/rbac.json#users`）、可写角色矩阵/用户表单、`/api/admin/users`、OIDC
  userinfo 适配层（Bearer → 剥离客户端头 → 注入可信头）；15 项 OIDC mock 测试。
- WORM（`a8bf1b5`）：`adapters/worm` 本地不可变对象库、retention/tombstone、
  append-only index；37 项门禁。边界：不是 S3 Object Lock。
- 付费长跑（`8978e62`）：`tools/soak_paid.sh` 四道闸、预算/token 上限、
  `paid-report.json`；真实付费 provider 未实跑，scripted e2e 通过。
- 集成修复（`80f92a9`）：管理台表单纳入真实浏览器 e2e（`forms=ok`）；
  `soak_real.sh` 失败路径 `printf --` 修复，失败会正确写 `phase=failed`。
- 验证：`tools/debug.sh` **57 passed / 0 failed**；docs 79/79；独立性 PASS；
  OIDC 15 tests；WORM 37 checks；audit sign 27 checks；paid/real soak 默认 SKIP。

## 2026-11-24 · 三路并行：M6 / 非对称签名 / 真实长跑

- M6 RBAC（`c5cf606`）：`.ui/rbac.json` 配置驱动角色矩阵 + 用户映射；
  `GET /api/admin/rbac`，`PUT /api/admin/roles`（owner），`PUT/DELETE /api/admin/users`（manage）；
  写 `rbac/role-update` / `rbac/user-update`；管理页只读表。
- 安全复核补丁（`e156d85`）：admin 的 manage 不能授予/撤销 owner，只有 owner 可以。
- 非对称签名（`83e4b3e`）：`adapters/audit/sign_export.py` 用 OpenSSH sign/verify；
  `anchor.py` 追加锚定链；`tools/verify_audit_sign.sh` 27 checks。
- 真实长跑（`9a7cf27`）：`tools/soak_real.sh` 默认 SKIP，需 `UI_MODEL_CMD` +
  `UI_SOAK_ALLOW_COST=1`；每轮真实 run + verify + 工具证据检查。
- 集成门禁：`tools/debug.sh` **57 passed / 0 failed**；docs 79/79；独立性 PASS。
- 边界：真实付费 provider 未实际调用（环境无可用 provider）；M6 页面仍只读；
  签名是 OpenSSH 非对称 + 锚定，不是 WORM；24h 未跑。

## 2026-11-23 · 多智能体第一轮集成

三个独立 worktree 并行，主 worktree 不参与实现；合并顺序 security → data → verify。

- `feat/security-runner-token` / `fc53795`：runner 无 token 拒绝启动；受信代理加
  `--trusted-proxy-secret`，无密钥 fail closed；密钥不进事件/journal。
- `feat/pg-migrations` / `a65f077`：幂等迁移 + `ui_schema_migrations`、任务优先级、
  queued/running cancel、worker 取消路径；真实 Docker Postgres live 通过。
- `feat/soak-metrics` / `ef373b0`：soak 改采 ui 子进程 RSS/fd、失败/超时记录；
  定位 lab_pack flake 根因是 mtime vs wall-clock。
- 集成后补修：
  - `.gitattributes` 强制 `*.sh/*.py` LF；
  - `lab_pack` 用 journal `fs/read` path+sha 判定输入，mtime 回跳不再把输入误判成产物；
  - 回归测试把输入 mtime 推到未来。
- `tools/debug.sh`：**57 passed / 0 failed**。
- **2h soak（新脚本）通过**：`phase=passed`、rounds=1429、failedRounds=0、
  journalChainOk=True；RSS 中位数 4484KB、max 4840KB、fd 5–8；
  first50 avg 4219KB / last50 avg 4495KB（+276KB，未证明泄漏，24h 继续看趋势）。
- 旧 2h soak 在 1405/1440 轮后因旧脚本进程检查退出 1；不是产品失败，也没有 `phase=passed`。
- checkpoint GC：`ui checkpoints --gc --keep N`，默认 dry-run；只保留被保留
  manifest 引用的 blob，清理 `.tmp-*`。

## 2026-11-23 · 企业硬化与审阅闭环

### 目标

把 UI-Harness 从“本地单用户 Agent Harness”推进到“可验证的企业单租户基础”：

1. 干净安装 / Web e2e / 长跑；
2. M1 受信代理 + RBAC；
3. Postgres 事件/任务/审批 adapter；
4. 增量代码索引；
5. Web review 历史 + 单文件回退；
6. 企业 M2–M6。

### 已完成

- **变更审阅**
  - checkpoint / diff / hunk review / restore；
  - 单文件 revert；
  - 自动 checkpoint（每个 turn 首次写操作前）；
  - review/revert 写 journal；
  - Web 审阅面板、历史、基线提示、单文件回退按钮。

- **代码索引**
  - `ui index` / `ui index --incremental`；
  - 文件/符号/trigram 风格路径匹配；
  - prompt 注入“相关文件地图”；
  - size + mtime 复用未变文件。

- **M1**
  - `ui serve --trusted-proxy loopback`；
  - `X-UI-User/UserId/Roles`；
  - 无 actor 401、viewer 写 403；
  - review/revert/approval 记录 actor。

- **Postgres adapter（L2）**
  - `ui_events` append-only + 触发器；
  - `ui_task_records` / `ui_approval_records` 物化；
  - `ui_claim_task` / `ui_heartbeat_task`；
  - 真实 `postgres:16-alpine` live 测试；
  - 最小 worker：claim → 真实 `ui run` → heartbeat → done/failed；
  - `--sync-events` 把 journal 增量回写。

- **M3 runner（L2）**
  - Docker 容器执行；
  - workspace-only 挂载、rootfs read-only、无网络、资源上限；
  - 超时 kill、输出上限；
  - live 测试覆盖 workspace/network/timeout/token/escape。

- **M4/M5/M6 基础**
  - `/api/metrics`；
  - `/api/audit/export`（含 seq/limit）；
  - 只读 `/admin`；
  - 浏览器 e2e 覆盖聊天页 + `/admin`。

- **验证**
  - 干净 target 构建 + doctor；
  - `lab_pack` flake 循环 20/20；
  - 真实浏览器 CDP e2e；
  - 2h soak 运行中（5s 一轮）。

### 关键修正

- **隐私边界回归**：自动 checkpoint 曾可能把 `.env`/`secrets/` 复制进 `.ui/checkpoints/blobs`。
  - 已修：checkpoint/index 统一跳过 `.env*`、私钥/证书、`secrets/`、`--private` 路径。
  - 测试：`checkpoint_skips_secret_files_and_private_dirs`、`index_skips_secret_files_and_private_dirs`。

## 2026-11-23 · soak 指标修复与 lab_pack flake 取证（worktree `ui-agent-verify` / `feat/soak-metrics`）

### 改动

- `tools/soak_long.sh`：不再用 `ps -o rss= -p $$` 采本 shell 的 RSS。
  - `/usr/bin/time -v` 可用时取 `Maximum resident set size`（RSS 权威来源）；
  - 否则 spawn 后轮询被测 ui 进程树：`/proc/<pid>/status` 的 `VmRSS`、`/proc/<pid>/fd` 计数；
    无 `/proc`（macOS）降级到 `ps -o rss=` + `lsof`；仍然拿不到就写 `na`，不编造。
  - 每轮日志、`$STATE` 的 `metrics`/`lastRound`、`$STATE.rounds.jsonl` 都写清
    `rssSource`/`fdSource`；`runnerShellPid` 只作对照，shell RSS 不再进入指标。
  - 每轮 run/verify 分别记录 max RSS、fd；新增单命令超时
    `UI_SOAK_ROUND_TIMEOUT`（默认 600s）。失败/超时写
    `RESULT ... status=fail stage=...`、state 的 `lastError`/`failedRounds`，state 仍是 tmp+mv 原子写。
  - 顺带修了 journal 链检查：以前 grep 整份累计日志，可能被上一轮的“哈希链完整”蒙混；
    现在只看本轮 verify 的输出。
- `tools/soak_status.sh`：展示指标来源、`lastRound` 的 run/verify 明细与 `lastError`；
  `phase=running` 时校验 `runnerPid` 是否真活着；旧 state 没有 `schemaVersion` 时明确警告
  “指标来源未知，旧脚本可能采的是 shell RSS”。
- `tools/verify_flake.sh`：默认 20 次单测 + 3 次 `cargo test --workspace`；失败时保留日志、
  `/tmp/ui-cli-*-labpack`（含 journal/inputs.jsonl/manifest），自动做“并行 vs 串行”对照与
  mtime/journal 取证；没有修改或放宽任何断言。

### 验证（WSL Ubuntu-22.04，2026-11-23 21:44–22:03）

- `UI_SOAK_SECONDS=10 UI_SOAK_INTERVAL=1 bash tools/soak_long.sh`：PASS `rounds=8`；
  ui run 的 RSS 3724–4280KB（`gnu-time-v`）、fdMax=8（`proc-fd-tree`）。
  同一轮的 shell RSS 约 3484KB，已经只作为 `runnerShellPid` 对照，不再冒充 ui 指标。
- `bash tools/soak_status.sh /tmp/ui-soak-long-state.json`：exit 0，`phase=passed rounds=8`，
  来源显示为 `rssSource=gnu-time-v fdSource=proc-fd-tree`。
- 降级/失败路径：`UI_SOAK_METRIC=proc`、`=ps` 各跑 3 秒均通过（分别打出
  `rssSource=proc-tree-rss` / `ps-tree-rss`、`fdSource=proc-fd-tree` / `lsof-fd-tree`）。
  用 `/tmp` 假 ui（`sleep 5; exit 7`）+ `UI_SOAK_ROUND_TIMEOUT=1` 验证超时：
  日志/state 明确 `rc=124 timedOut=1`、`phase=failed`、`lastError=round=1 stage=run ...`，
  超时进程树被清理。说明：ui verify 常只有十几毫秒，短于采样窗口时 `fdMax=0 fdSource=na`
  表示“没采到”，不伪造；ui run 的 RSS/fd 是验收主指标。
- `bash tools/verify_flake.sh`：单测 20/20、全量 `cargo test --workspace` 3/3 全绿
  （单测约 1.8s/次，全量约 30–36s/次）。连续两轮 20+3 都没有复现 flake；第二轮是在
  机器 loadavg≈10、其他任务并发时跑的，仍然全绿，进一步说明不是并行本身导致。
- flake 取证（历史残留 + 机制复现）：
  - 在 `/tmp` 里找到一次真实失败现场 `ui-cli-62356-labpack`：`manifest.jsonl` 有 3 条
    （`artifacts/metrics.json` + `fixtures_input.txt` + `sc.json`），`inputs.jsonl` 为空，
    正好会触发该测试的两条断言（“产物 1 个”“输入要记下来”）。
  - 对比 45 个 labpack workspace：正常 run 的 `sc.json`/`fixtures_input.txt` mtime 比
    journal 首事件早 5–117ms；该失败现场偏偏晚 400ms。
  - 用 `/tmp` 辅助脚本做对照：mtime 正常时 manifest=1 且 inputs 含 fixtures；
    把这两个文件 mtime 手动 +1.5s 后，`lab pack` 得到 manifest=3、inputs 为空。
    机制确认。
  - 结论：不是并行竞争，也不是自动 checkpoint 引入；根因是 `lab_pack` 用 wall-clock
    的 `run_start` 去比较文件 mtime，WSL2 墙钟回跳（`docs/28-isolate-copy.md` 已记录该现象）
    时，把 run 之前就存在的输入文件误判成“本轮产物”。`lab verify` 对 3 个产物仍报“包自洽”，
    所以测试里的“产物 1 个”断言才是拦截点。
  - 产品侧修复不在本 worktree 范围；建议后续改用 journal/checkpoint 边界或单调时钟判断
    “本轮新写完的文件”，不要直接比 wall-clock ms。

### 当前问题

- **24h soak 未完成**：`/tmp/ui-soak-24h-state.json` 停在 `rounds=19`、`updatedAt=20:20`；
  `soak_status.sh` 判心跳过期（exit 1），`phase` 仍是 `running`（旧脚本没有 finished 语义）。
- **当前 2h soak 在跑**：20:21 起 7200s、5s 一轮；22:03 检查时 `phase=running`、
  `rounds=1196`、心跳 age=4s（未杀，未改其 state/日志）。预计 22:21 结束。
- ~~trusted-proxy loopback 可被本机进程伪造~~：已加 `--trusted-proxy-secret`，
  无密钥启动 fail closed；仍需生产环境用 Unix socket/mTLS 进一步收口。
- ~~runner 默认 token 为空~~：runner 现在无 token 启动即退出。
- ~~`lab_pack` flake~~：已修：用 journal 的 `fs/read` path+sha 识别输入，
  mtime 扫描不再把未变输入升级成产物；回归测试把输入 mtime 推到未来。
- ~~checkpoint blob 没有 GC~~：已加 `ui checkpoints --gc --keep N`，默认 dry-run。
- ~~review 是“先写文件再写 journal”~~：已改成先写 `review/intent`，再 apply/error；
  `--pending` / `--reconcile` 可对账 dangling intent；`unknown` 不自动改盘。
- 审计导出已支持可选 HMAC-SHA256（`UI_AUDIT_HMAC_KEY`），但 WORM/非对称签名未做。
- M6 用户/角色/策略管理、合规试点未做。

### 下一步

1. M6 用户/角色/策略管理；
2. RC 阶段再跑 24h。

### 常用命令

```bash
cargo test --workspace
bash tools/verify_docs.sh
bash tools/verify_independence.sh
bash tools/verify_flake.sh
bash tools/verify_postgres_live.sh
bash tools/verify_postgres_worker.sh
bash tools/verify_runner_live.sh
python tools/browser_e2e.py --ui out/ui.exe
bash tools/soak_status.sh /tmp/ui-soak-2h-state.json
```
