# 变更记录

由 `bash tools/changelog.sh` 从 git 历史生成，不要手改。
每条按类型分组：新功能 / 修复 / 工程 / 文档。

## v0.1.0（首个版本） · 2026-11-16

**工程**

- release packaging with self-verify, secret scanner, user-facing README (3 parallel agents)
- watch git refs so --version reflects HEAD
- recompile when git HEAD moves so --version stays honest
- portable paths, --version with commit, strip (15M->1.9M), preflight, dynamic ports

**文档**

- engineering status (P0/P1 done, strip done)
- engineering analysis (8 issues, costed plan)
- status snapshot (per-area completion)
- gap analysis (capability / evidence / engineering)

**其他**

- 7-attack verification pack + independent python journal verifier + docs/22
- trust boundary in doctor+security; team apply opt-in; consult analysis
- generic OpenAI-compatible adapter + review brief + runner
- CLI + web switching (journal per session, history rebuilt); test.sh now propagates cargo exit code
- Windows second pass: real model + serve verified; fix cmd quoting and console UTF-8
- Windows 实机: ui.exe 跑通；修 BOM/CRLF patch/grep 退化/路径显示；文档 18-windows
- 验证: 契约自检 T1-T7 实跑 21/21（含真模型 T4）
- G: 插件系统（进程 + 静态能力声明，plugin_call，拒绝非法声明）
- C: provider 注册表（.ui/providers.json + --provider + ui providers）
- F: 工具面 7 -> 12（grep/patch/todo/tree/fs_mv）
- A3/D/H: --append-system-prompt、子进程 env 清理、Apache-2.0 许可；ui prompt 调试命令
- A4: 工具白名单（--no-tools/--tools）+ 用别人的尺子自评（57/81）
- 对标: 开源 harness 全景（9 个被同一基准量过）+ 自评
- --accept 验收闸（失败返回 3）+ DSH 能力面对标
- plan 工具提交计划（协议内）+ 自动 apply + apply 后汇总；真模型实测
- 协作模式: ui team（拆解 -> workflow 并行隔离 -> 汇总）+ 门禁 + 文档
- 鉴权: 默认要求 token，?t= 种 Cookie，--token off 可关
- 宽度 >=100 时的「当前步」右栏，并修复终端尺寸探测
- 工具: 清理一次性脚本
- 工具: 仓库初始化、备份（双盘镜像）、文档 12-repo
- 首个可用原型

## v0.1.1 · 2026-11-16

**工程**

- untracked scratch files no longer mark a build dirty
- dump the failing step log into the diagnostic step (and fix the log path)
- keep step log at a stable path so the failure artifact has content
- on failure print the last 40 lines of the failing step
- call tools/ci.sh instead of duplicating steps (version check ran before build)
- drop remaining scratch scripts
- remove internal scratch scripts from the repo
- clean temp scripts before first push
- build before version check; gate count is dynamic
- local ci.sh + GitHub Actions workflow; sync skips when source==target

**文档**

- note that CI is verified in a clean checkout

**发布**

- rebuild 0.1.1 from the tagged commit; refresh status numbers
- v0.1.1 (first green CI: journal multi-writer race fixed)

**其他**

- read length under the same lock as the read (CI caught a real multi-writer race)
- viewer check uses python3; drop the deleted _node.sh dependency
- mcp test uses an absolute fixture path; drop workspace warnings

## v0.1.2 · 2026-11-16

**新功能**

- observed effects for shell/plugin/mcp (effect/observed; UI_OBSERVE=0 to disable)

**工程**

- remove scratch scripts
- rebuild after README update
- cross-compile ui.exe on every push (minGW on ubuntu runner)

**文档**

- pre-public pass (SECURITY.md, sanitize personal path, version bump)
- status snapshot at v0.1.1 (CI green, real-model lab verified)

**其他**

- artifacts were nested twice and counted as inputs (found by a real model run)

## v0.1.3 · 2026-11-16

**新功能**

- OS sandbox on Linux via Landlock (fail-closed; zero deps, no root)

**文档**

- hands-on audit walkthrough (demo-audit.sh + quickstart)
- use a real conversation as hero; fix screenshot labels
- rewrite README around the problem it solves; add screenshots
- generated CHANGELOG (tools/changelog.sh)

## v0.1.4 · 2026-11-17

**文档**

- windows sandbox plan (3 tiers, risks, acceptance)

**其他**

- Job Object limits + guaranteed tree reclamation (no orphans on normal exit)

## v0.1.5 · 2026-11-17

**修复**

- cap journal memory buffer (soak found 5x RSS growth); add --max-steps; soak tool + report

## v0.1.6 · 2026-11-17

**修复**

- journal write failures are fail-closed with actionable errors (41 gate items)

## v0.1.7 · 2026-11-17

**其他**

- streaming verify/replay (memory O(1)); bench harness; perf report

## v0.1.8 · 2026-11-17

**工程**

- annotate the FAIL lines and the gate summary
- emit failure tail as annotations so it can be read via API
- put failure diagnostics into the run summary

**其他**

- a missing journal is an empty one, not an error (CI caught it)
- 飞行记录仪界面落地（日志/当前步右栏/固定审批/动效）
- unify cargo, build windows in the copy, tolerate env-less landlock signal deaths
- journal open scans only the tail; catch_up reads from offset (O(1) memory on 300k-event logs)
- 克制的动效系统（入场/数据生长/审批条/盖章）+ 动效录屏
- gpt-image-2 方向板 + 纸面实验室编号/验证章 + UU 设定

## v0.1.9 · 2026-11-17

**工程**

- drop scratch scripts

**其他**

- observation via inotify (85ms -> 5ms per call on 20k files), scan fallback

## v0.1.10 · 2026-11-17

**其他**

- verify reads only seq/prev/kind/callId (549ms vs 664ms on 300k events)
- 视觉精修（masthead/字阶/日志式工具行/1280 仪表条）

## v0.1.11 · 2026-11-17

**工程**

- lockfile 0.1.10

**其他**

- streaming export (112MB -> 3.5MB on 70k events); refuse to export a tampered journal
- 流式与右栏动效按帧合并，消除整块重绘的卡顿感

## v0.1.12 · 2026-11-17

**其他**

- copy and hash in one pass (incremental sha256); fix mixed build roots
- 树结构视觉层（右栏 spine/节点码、时间轴节点）
- tag by explicit SHA (parallel work makes HEAD unsafe)
- 信息架构收口（4 个真入口、会话单职责、低频操作进更多菜单）

## v0.1.13 · 2026-11-17

**其他**

- xxHash64 manifest + content-based changed detection (-20%); fixes the >2MB blind spot
- GPT 数据树背景板 + 缓慢漂移/光晕，背景随二进制走

## v0.1.15 · 2026-11-17

**文档**

- Qoder knowledge engine teardown (mechanism vs marketing); fix bench path guard
- regenerate changelog through v0.1.13

**其他**

- build a clean checkout of HEAD (catches half-committed files); 0.1.15
- auditable cards + knowledge/emit & /use events (K1+K2)
- 文件卡/运行态与 900 布局收口；实验室血缘原型
- unify skip lists, normalize manifest keys, fail loudly; docs: qoder teardown + memory design
- 工作区/能力/实验室主画布 + 文件预览 + 运行态条
- assert the isolate manifest really uses xxh format (42 items)

## v0.2.0 · 2026-11-18

**工程**

- drop scratch driver (0.2.0)
- drop scratch driver
- surface the failing test names in annotations (logs need auth, annotations do not)
- lockfile 1.0.0

**文档**

- record the unreproducible CI flake honestly
- theory of auditable memory/knowledge (3 impossibility results, 4 experiments, literature review)
- README 更新到 v1.0 网页端（四工作台/step trace/能力矩阵/首开引导）

**发布**

- withdraw v1.0.x, adopt 0.x semver with a verified 1.0 gate (docs/34)
- 1.0.0 (README numbers, v1 checklist closed, changelog)

**其他**

- close the four secrets read paths, strict tool-arg parsing, web path traversal and boundaries (external review, 2026-11-17)
- we are a local audit log, not a transparency log
- named journal events (memory/used, effect/observed) reach the SSE stream and the page; 1.0.1
- step trace 时间刻度与决策/审批耗时
- fail-closed check must not poison the shared build dir
- 遥测状态栏、预算 sparkline、运行波形与扫描束
- apply reports files the child deleted (never auto-deletes)
- P1 store + retrieval + memory/used audit trail; knowledge bind; v1 gate items
- tests must compile for the Windows target; prompt says cmd (not PowerShell) since that is what runs
- 工作区/能力/实验室首次进入的上下文提示
- report deleted files (not silently ignored); docs: record what K1/K2 actually delivered
- non-Linux Watcher stub + fail-closed Windows build (it was reporting success while failing)
- 首开 3 步教练、活动栏标签与空状态上手提示
- 能力矩阵（分组/effect/审批门/过滤）

## v0.2.1 · 2026-11-18

**工程**

- drop scratch driver
- cache the mingw toolchain instead of apt-installing it every run (28min -> seconds)

**其他**

- chat stream offline checks, snapshot approval cleanup, stricter SSE ordering test; 0.2.1
- index ci_mingw.sh

## v0.2.2 · 2026-11-20

**工程**

- drop scratch drivers; docs say 0.2.2
- drop scratch driver
- 0.2.1 clean

**文档**

- generate the status numbers from scripts (they had drifted 2x)
- Word 安全编辑 skill（副本 + OOXML 文本节点 + 结构校验）
- 文档安全编辑 skill（副本 + 最小编辑 + 结构校验）及调研
- match the kernel again — two redaction tiers, spill lifecycle, honest gaps

**其他**

- the web surface now redacts before it leaves the process (SSE, /snapshot, tool store); 0.2.2
- queue case needs the server taskId; CI must not silently skip the chat check
- allowlist the leak-canary fixture so the secret gate stays honest
- docs gate was red on its own comment and three stale refs; add web-leak baseline
- core+tools: annotate the last five key-shaped fixtures, keep the secret gate honest
- promote the privacy + docs-consistency gates, fix kit row 6
- redact-before-journal door, declarable privacy list, spill retention

## v0.3.0 · 2026-12-01

**新功能**

- harden privacy boundaries and polish web UI

**修复**

- 管理台表单浏览器覆盖与 soak_real 失败路径

**工程**

- Cargo.lock 强制 LF
- 强制 shell/python 使用 LF，修跨 worktree 脚本执行
- drop scratch driver

**文档**

- bind release status to final v4 RC
- 同步状态快照与残余/评测记录
- 收口文档重号与状态快照生成器

**发布**

- close 0.3.0 acceptance (24h soak passed, 120-task bench done)

**其他**

- keep kernel hashes out of credential stream
- keep snapshot metadata out of credential stream
- close approval redaction bypass for 0.3.0 RC
- enable user namespaces for Linux read sandbox
- retry 统计仅限 model_error
- 判定额外文件并补自测
- 追加 404/302 真实修改任务结果
- 真实代码修改任务结果
- 真实仓库 pilot 结果
- 真实多仓库评测框架（合成 fixture 自测，无真实结果）
- 收口二轮评审残余（管理面锁内二次鉴权/lab shell 构造/文档边界）
- 0.3.0 基线 24h 通过记录
- 二轮评审 P1/P2 收口记录
- 会话/工作区映射、lease_lost 收尾与 JSON claim/stdin 同步
- 补齐 0.3.0 布尔开关并隔离 WORM 测试时钟
- serialize management writes and harden web boundaries
- grep/fs_search/tree 与写入口统一过滤敏感名
- 二轮评审 P0 修复记录
- 读例外按真实路径判定，敏感名接入读入口与 /api/file
- 遮蔽 workspace 敏感路径并限制请求与输出
- 加固 aud、身份主键、SSE 超时与 upstream 传输
- 关机时使用持久目录
- 支持断点续跑并按活跃时长补足
- bump version to 0.3.0
- 第三轮并行开发记录
- wrapper 缺 ui.exe 时尝试构建
- 串起 userinfo 适配层到 /api/admin 的真实 e2e
- add export -> sign -> anchor -> WORM pipeline
- 增加真实付费 provider 1 轮 smoke 入口
- 第二轮并行开发记录
- 可写管理台、.ui/users.json 用户存储与 OIDC userinfo 适配层
- 增加付费 provider 长跑包装器
- 本地 WORM 风格审计导出对象库（L2，可选）
- 三路并行开发记录
- 只有 owner 能授予/撤销 owner
- RBAC 角色矩阵与用户映射最小闭环
- 导出支持可选非对称签名与锚定链
- 增加真实 provider 长跑脚本
- 导出支持可选 HMAC-SHA256 签名
- pending/reconcile 对账 dangling intent
- 先 intent 后改文件，补 error 审计
- gc 保留窗口与未引用 blob 清理
- 2h soak 通过记录
- 更新审阅/索引/企业 L2/验证与当前状态
- 多智能体第一轮集成记录
- 避免测试字面量触发密钥扫描
- 用 fs/read 身份防止 mtime 回跳把输入记成产物
- 指标改采 ui 子进程 RSS/fd，补失败/超时记录与 flake 取证
- 幂等迁移、任务优先级与 worker 取消
- runner 强制 token，受信代理加共享密钥（fail closed）
- 自动快照/索引排除密钥与私有路径；补 worklog
- 状态检查与 24h 运行说明
- 进度状态文件与进程检查修复
- 导出支持 seq 范围与条数上限
- 浏览器 e2e 覆盖 /admin 并修复 target 选择
- 只读管理面与当前身份展示
- lab_pack flake 20 次循环
- 受权限保护的 journal 审计导出
- 受保护的 Prometheus 文本指标
- 容器隔离执行契约与 live 测试
- worker 增量同步 journal 事件
- worker 真实 ui run 端到端
- worker 失败路径写 failed
- 最小 Postgres worker claim/run/heartbeat 协议
- Postgres lease 续租与过期重领
- Postgres 任务 lease 单次领取
- Postgres 任务/审批物化与状态同步
- CDP 真实浏览器 e2e（首屏+变更面板）
- 真实 Postgres 16 导入与不可变触发器验证
- 审批记录受信 actor
- Postgres 事件镜像 schema/导出/导入契约
- 增量索引按 size+mtime 复用未变文件
- 单文件回退按钮与 /api/revert 审计
- 受信代理身份与最小 RBAC 写权限
- 干净构建与长跑脚本入口
- M1 受信代理/RBAC 边界
- 零依赖代码索引；快照上限、rename/prune、Web 基线历史
- 首次写操作前自动 checkpoint 基线
- 单文件 revert 与 run --checkpoint 基线
- CLI/Web review 写入 journal 审计链并重放
- 变更审阅面板与 checkpoint/diff/review API
- 展示 hunk id；同步 review 文档
- 零依赖 hunk 级 accept/reject 与 pre-review 回滚点
- 零依赖 workspace 快照、diff 与 restore
- 固化零依赖边界与门禁；企业能力限定为可选 adapter
- 单租户路线图、Phase 0 架构与运维 runbook
- 以 workspace 为 cwd，修复 Landlock 下相对写入失败
- Windows 使用 cmd /C 启动插件
- 统一进程组/Job supervisor；tool 缓存按 session 隔离
- journal 单扫对齐、Hub 窗口提示、exec 有界等待
- journal 单扫、Hub 窗口提示、统一 exec 环境/沙箱
- CI 用 start /b 验证 Job 进程树回收
- 协议 repair usage 计费回归
- UI journal replay、tool_chars 默认、协议重试计费、fuzz/soak/Windows runtime 门禁
- UI journal replay、tool_chars 安全默认、协议重试计费、journal fuzz/Windows runtime CI
- shell 完整输出落 spill 回归
- 补 USD/poison 回归；队列锁 poison 恢复
- Windows Job 先挂起再 assign；resume 重放过策略；Hub 锁中毒恢复
- grep/MCP Landlock 与记忆记账时序
- read 与 stream_verify 共用字节级判定
- Linux Landlock 沙箱与子进程隔离
- 同步文档锚点与插件门禁；journal 保留字段防覆盖
- 限制工具输出缓存，MCP/grep 清理环境并超时回收
- 会话事件/SSE 重连与插件执行收口
- 硬化插件/日志/上下文/Web 边界
- 可选 LibreOffice 视觉抽查；formatter 文档收口
- date/amount formatter + --part 页眉页脚替换
- 非 .edit 目标默认拒绝，--force 才可绕行
- 按标签 key 语义定位 + styleFrom；真实申报表验证
- styleFrom 模板格 + paragraphs 多段；用真实申报表验证
- 对比真实申报表的结构与长文本排版差距
- table-fill-map 批量填表；用真实申报表验证
- table-fill 只填空白/占位符，保留单元格与表格格式
- agent 端到端跑通 skill；临时文件移入 .ui/tmp

## v0.4.1 · 2026-12-13

**新功能**

- refuse to finish a turn with unrecovered write failures

**工程**

- add chunked 24h soak workflow
- run release branches
- ignore side build directories

**文档**

- record 0.4.1 24h soak pass
- update README for 0.4.0 RC and audit skill
- remove marketplace wording
- remove marketplace framing from skill doc
- record 0.4.0 skill and status
- record the F5 archive batch and refresh the status snapshot
- re-pin the round-1 evidence to the commits it was measured on
- keep the roadmap's build.rs reference anchor-safe
- record the round-1 verification results in the roadmap
- refresh the status snapshot for the write-recovery batch
- add the evidence-driven improvement roadmap after 0.3.0
- record the v0.3.0 tag in changelog and status

**发布**

- 0.4.1 grep single-file hotfix
- prepare v0.4.0

**其他**

- single-file paths must return matches
- keep state/workspace on persistent Linux paths
- avoid task-id false positive in secret scan
- respect explicit UI_BIN and document binary selection
- auditable-change MVP with bundle verification
- single-run 40/40 modify result
- resolve second-run failures, diagnostic 40/40
- two full single runs, 38/40 and 37/40
- final single 38/40 and diagnostic 40/40
- no cfg gating; task-level limits; 40/40 diagnostic
- marker-scope and strict boundary; task limits
- final single-run 33/40 results
- exact signature/marker formatting; bench max-tokens
- keep workspace to required files
- require exact signature and defined symbols
- record max-steps 32 infeasibility
- allow max-steps override and record r2b
- require final answer to name the task symbol
- merge rechecked 40 task results
- mark DeepSeek 402 failures
- DeepSeek 40 modify results
- DeepSeek vs qwen3 modify comparison
- require-write 5-task result
- add --require-write to reject zero-write completion
- record think=false A/B results for flask-m02, axios-m02/m04
- attach --require-write to code-modification tasks
- checksum only the runner's own files, not caller logs
- archive each task's journal and diff with checksums
- stop the clean-checkout probe from deleting its own worktree

## v0.4.2 · 2026-12-13

**发布**

- v0.4.2 CLI help

**其他**

- add per-command help

## v0.5.0 · 2026-12-15

**工程**

- build Linux release on Ubuntu 22.04 for glibc compatibility

**文档**

- record Linux glibc and Windows package support
- add install and Linux packaging flow

**发布**

- v0.5.0 user workbench

**其他**

- record per-role usage in journal
- compact planner snapshot
- experimental planner/executor model wrapper
- per-run max steps, default app route, record export
- make /app the default and add record export
- add derived RunView projection
- failure state, retry, per-file revert
- Ledger empty/record views and hunk review
- hunk-level review and Ledger refinements
- LEDGER aesthetic, no-store app assets
- apply GPT-6.3-Astra workbench CSS
- honor mode switch and disable startup-only params
- add /app workbench phase 0-1
- UI V5 architecture and workbench prototypes

## v0.5.1 · 2026-12-15

**新功能**

- first-run setup wizard and packaged adapter

**发布**

- v0.5.1 first-run setup

## v0.5.2 · 2026-12-15

**新功能**

- per-run tool selection

**发布**

- v0.5.2 per-run tool selection

**其他**

- expose verify API and record verification

## v0.5.3 · 2026-12-15

**发布**

- v0.5.3 provider switching and fusion review

**其他**

- per-run provider selection
- persistent planner takeover after protocol failure
- optional reviewer and one replan
- stop repeating planner usage and aggregate role usage across repairs

## v0.5.4 · 2026-12-15

**发布**

- v0.5.4 record replay

**其他**

- add record event replay

## v0.5.5 · 2026-12-15

**发布**

- v0.5.5 fusion planner budget

**其他**

- cap planner takeover token budget

## v0.5.6 · 2026-12-16

**发布**

- v0.5.6 require-write toggle

**其他**

- per-run require-write toggle

## v0.5.7 · 2026-12-16

**文档**

- note fusion budget precheck in 0.5.7

**发布**

- v0.5.7 session search

**其他**

- check planner budget before calls
- search and paginate sessions

## v0.5.8 · 2026-12-16

**发布**

- v0.5.8 stabilization

**其他**

- cover /app workbench in browser e2e

## v0.5.9 · 2026-12-16

**修复**

- utf-8 output for browser e2e

**工程**

- run browser e2e on windows

**文档**

- record browser e2e in CI

**发布**

- v0.5.9 session archive

**其他**

- archive resumable sessions

## v0.5.10 · 2026-12-16

**新功能**

- runview native events and project picker

**发布**

- v0.5.10 native RunView events

## v0.5.11 · 2026-12-17

**发布**

- v0.5.11 frontend affordances

## v0.5.12 · 2026-12-17

**新功能**

- mark unsaved file edits and bind Ctrl+S
- resolve editor, category, workspace and task tree limits
- IDE file viewer, grouped tools, workspace picker and task tree
- restore splash, UU, theme, palette, tour and budget

**修复**

- update shifted agent anchors for docs gate

**文档**

- sync status with v0.5.12 tag
- release notes and status for v0.5.12

**发布**

- v0.5.12 unified product modals

**其他**

- instrument rail css v2
- atelier ledger css preview and configurable model timeout

## v0.5.13 · 2026-12-20

**新功能**

- stream fusion audit events to hooks
- harden auditable-change for macOS and secrets
- audit fusion subcalls and failed-call usage
- add explicit project root for project picker
- audit chain rail and quieter motion

**修复**

- P2 OIDC userinfo https and docs sync
- P1 session sync, config baselines, revert intent and fusion reset
- address review P0 auth, provider launch and prompt decoupling

**文档**

- refresh metrics after review fixes

**发布**

- v0.5.13 review fixes and audit rail

**其他**

- extract audit helpers module
- extract WebHooks module
- extract SSE module
- extract auth helpers module
- extract HTTP response helpers
- extract agent model call module
- extract project picker module
- harden Windows Chrome e2e startup
- add intro and focus motion to workbench

