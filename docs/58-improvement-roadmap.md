# 58 · 完善路线图（0.3.0 之后，证据驱动）

> 结论先说：**这一版的短板不在内核可靠性，而在"让模型把改动真正落下去"这一层。**
> 正式评测 120 个任务里，只读题 **79/80** 通过，修改题 **4/40** 通过。37 次失败中
> **28 次一个字都没改**，而这 28 次里出现的编辑错误 **17 条有 15 条是"原文匹配不上"**
> （11 条"没找到"+ 4 条"出现多次"），并且 **没有一次改用 `fs_write` 兜底**、
> **没有一次编辑成功**。同期 `journalChainAndClosureOk = 120/120`、
> 0 timeout、0 runner error——账本、沙箱、进程回收都没出事。
>
> 所以问题不是"模型笨"也不是"内核不稳"，是**工具层给的回执不足以让模型自我纠正**，
> 而**内核允许它带着未恢复的写失败体面收工**。这两条都在 20 行代码的量级上。

本报告只做两件事：把已验证的事实钉在证据上，然后把剩下的活按"杠杆 × 严重度"排序。
不含任何未跑过的数字——所有"目标"都标了"目标"。

---

## 1. 证据（每条都能自己核对）

| # | 证据 | 位置 | 关键数字 |
|---|---|---|---|
| E1 | 正式评测聚合分析 | `out/bench/rc-0.3.0-final-rust1.100-clean-20261128-qwen3-v4/analysis.json` | 10 仓库 / 120 任务 / 83 成功 / 37 失败；read 79/80、modify 4/40；tokens 2 496 615；toolCalls 523 |
| E2 | 失败分型 | 同上 `failureClasses` | `noCodeChange` 28、`changedButTaskVerifyFailed` 8、`generatedSyntaxError` 1 |
| E3 | 编辑用量剖面 | 同上 `modificationToolUsage` | 40 个 modify：12 个发过 `fs_edit`、12 个发过 `fs_write`、13 个改到了东西；28 个 no-change 里 **10 个发过 fs_edit、0 个发过 fs_write**、编辑尝试 16 次、**成功 0 次** |
| E4 | 编辑错误分布 | 同上 `editErrors` | 没找到要替换的原文 11、原文出现 2 次 2、原文出现 39 次 2、缺少参数 `old` 1、DENIED 1 |
| E5 | 逐任务记录 | 同上 `aggregate.json` `records[]`（120 条） | 例：`axios-m01-JoinUrlPath` 113 815 tokens / 24 calls / changed 0 / run rc=1 |
| E6 | 完整性 | 同上 `integrity` | index 120/120 ok、journal 链与闭合 120/120 ok、timeout 0、retry 0、runner error 0 |
| E7 | 结束原因 | 同上 `runEndReasons` | done 117、step_budget 3 |
| E8 | 评测产物留存 | `out/bench/…/runs/<repo>/<task>/` 只有 `report.json` / `report.md` / `run-manifest.json` / `stdout.txt` / `answers/`；WSL 侧 `find /home/fairy/ui-bench -name journal.jsonl` **为空** | 120 份 run 级 journal 未归档 |
| E9 | 任务口径 | `out/bench/…/tasks/axios.json` 的 `axios-m01-JoinUrlPath` | 要求"在 `lib/utils.js` **末尾**实现函数"，并在实现前后原样保留两行标记——本质是**插入**任务 |
| E10 | 0.3.1 的实现（第 1 轮批次，已推送 `b5dab0a`） | `out/worktrees/edit-recovery-031-valid`，分支 `fix/0.3.1-edit-recovery` 已 rebase 到 main `bd2d02b`，领先 **8 个提交**（feat / fix(tools) / docs ×5 / chore）；F5 批次另见 E14 | `ui-core/src/agent.rs` +518、`tools.rs` +300/−8、`ui-cli/src/render.rs` +39、`main.rs` +4、新增 `ui-cli/tests/edit_recovery.rs`（61 行）与本报告、`Cargo.toml` 版本 0.3.1 |
| E11 | 该实现的验证状态 | WSL Ubuntu-22.04 跑 `cargo test --offline -p ui-core -p ui-cli`（`CARGO_TARGET_DIR=target-031`，rustup 1.100） | **exit 0，499 passed / 0 failed / 1 ignored**（在提交 `e62f5db` 上重测；main 是 484，本批 **+15**：`agent.rs` 7 条、`tools.rs` 7 条、`ui-cli/tests/edit_recovery.rs` 1 条） |
| E12 | 发布状态 | `v0.3.0 → eea034d`，main `bd2d02b`，CI run 154/155 均 success | 24h soak 8470 轮 0 失败；277 提交 / 19 标签 |
| E13 | 门禁与环境 | `bash tools/debug.sh`（57 项）、`tools/env.sh`、`tools/verify_head_clean.sh` | rebase 到 `bd2d02b` 后重跑，并在提交 `e62f5db` 上再跑一次：**57 项全绿，exit 0**（采集在 `target-031/round1-final.log`）。首轮曾是 56/57，唯一红的"干净检出可构建"是**环境红不是代码红**：脚本里的全局 `git worktree prune` 在 WSL 下把本 worktree 的 `.git/worktrees/<id>/` 当孤儿删了，工作树一度与 HEAD/index 失联（手工重建 admin 目录 + `git read-tree HEAD` 复原，改动未丢）。改后：不再全局 prune、linked worktree 改走 `git archive` 导出同一 ref（实测 `检出方式：archive` → 干净导出构建出 `ui 0.3.1 (commit e62f5db-dirty)`、知识单测 11 passed、整条门禁 PASS）；`env.sh` 统一翻译 Windows 形式的 `gitdir:`，`verify_docs.sh` 在 worktree 里也真绿（**86/86**，exit 0）。导出版本号带 `-dirty` 后缀是**故意的**：`ui-cli/build.rs` 跑的那句 `git status --porcelain --untracked-files=no` 一旦拿不到"干净"的证据就写 dirty，宁可难看不可说谎 |
| E14 | F5（第 2 轮 2.1）： runner 任务级证据归档 | `tools/bench_repos.py`（`archive_task_evidence` / `workspace_diff` / `git_env`）、`tools/test_bench_archive.py`、`tools/verify_bench_repos.sh`、`tools/debug.sh` 第 58 项 | 每个任务在工作区清理前把脱敏 journal 与 `changes.diff` 落到 `archive/<repo>/<NN>-<task>/attempt-N/`；`run-manifest.json` 记 `archive` 段与逐文件 SHA-256，`SHA256SUMS` 可 `sha256sum -c`；自测 PASS，`verify_bench_repos.sh` **29 通过 / 0 失败**；新门禁抓到真实缺陷：`env.sh` 导出的 `GIT_DIR` 会让 `git -C <workspace>` 读错仓库，`git_env()` 统一剥离 |

代码位置（main `bd2d02b`）：`fs_edit` 匹配在 `ui-core/src/tools.rs:339-380`
（错误串在 `:365` 与 `:367-371`），工具清单与参数表在 `ui-core/src/tools.rs:864` 的
`registry()` 与 `:1058-1067`；"无工具调用即收工"在 `ui-core/src/agent.rs:1330`；
步数上限在 `ui-core/src/agent.rs:1105-1106`。

---

## 2. 缺陷清单（按"杠杆 × 严重度"排序）

### F1 · `fs_edit` 匹配失败后，回执没有可操作信息（P0，**本批已实现**）

- **现象**：模型给一个它以为存在的 `old`，工具只回一句"没找到要替换的原文"。
- **证据**：E3 + E4——28 个 no-change 失败里 16 次编辑尝试、0 次成功；15/17 条错误是匹配类。
- **机制**（行号是 main `bd2d02b`，即 0.3.0 现场）：`ui-core/src/tools.rs:365` 的 `ToolResult::err("没找到要替换的原文")` 不带
  文件长度、不带出现行号、不带"要不要改用 `fs_write`"的提示。模型的下一步只能再猜。
  多次匹配分支（`:367-371`）给了次数但也不给行号——E4 里"出现 39 次"就是模型拿一小段
  公共文本（如 `}` 或 `return`）当锚点的典型结果。
- **修法**（都落在既有文件里，不新增依赖）：
  1. `count == 0` 时回：文件字节数/行数 + "该片段不存在；先用 `fs_read` 取回目标片段，
     或（若任务是插入）改用 `fs_append`/`fs_write`"；
  2. `count > 1` 时回：**各次出现的行号**（只给行号与计数，**不回显正文**——
     回显会把文件内容再复制一份进 journal 与网页出口，绕开 docs/23 里那条脱敏门的初衷）；
  3. 提示层补一句编辑纪律（见 F4）。
- **已实现**：`tools.rs:381` 起三种回执各就各位——0 次给"行数 / 字节数 + 下一步"，多次给
  "各次起始行（最多 8 个）+ 计数"，空 `old` 改判为参数错误（空串会匹配每一处）。钉住的测试：
  `edit_failure_receipt_names_the_way_out_without_echoing_content`（断言回执里**不含**文件正文片段）、
  `ambiguous_edit_receipt_gives_line_numbers_not_content`、`empty_old_is_reported_as_a_bad_parameter`。
- **验收**：`ui-core` 单测覆盖三种回执形状（0 次 / 多次 / 成功）——**已达成**；`bash tools/debug.sh`
  57 项全绿——见 E13；复测时 `editErrors` 里"没找到"占比显著下降（目标，不是结果，属第 2 轮）。

### F2 · 插入型任务被迫"猜锚点"，缺一个原语（P1，和 F1 同源，**本批已实现**）

- **证据**：E9——40 个 modify 任务的写法是"在文件末尾实现一个函数"。用 `fs_edit` 做
  追加，必须猜一段"文件末尾恰好存在的原文"，猜错就是 F1。
- **机制**：`registry()`（main `ui-core/src/tools.rs:864`，本批后在 `:956`）里写侧只有 `fs_write`（整体覆盖）
  和 `fs_edit`（精确替换）。整体覆盖要求模型先拿到**全文**——大文件里模型往往只 `fs_read`
  了片段，于是它不敢用，就卡在 F1。0.3.1 worktree 的恢复提示里已经写了这句
  （"不要把任务要求插入的标记当作 `old`"），但没给出口。
- **修法**：加一个最小的 `fs_append(path, text)`，效果档位与 `fs_write` 同类
  （写 + `effect/observed` 实测），不引入新语义、不改事件格式。
  比在 `fs_edit` 上塞 `at: "end"` 更好：`fs_edit` 的"精确原文"契约保持单一，
  审计时 `patch` 的形状也更干净。
- **已实现**：`fs_append` 进 `registry()` 一份清单（第 14 个），`fs_append_effects` 声明
  单个 `fs.write` 效果、`idempotent: false`；正文**原样**追加、不补换行、不代模型创建文件
  （"悄悄改写参数"属于把失败当成功那一类）。`ui doctor` 的参数样例同步补上（`ui-cli/src/main.rs`）。
  钉住的测试：`fs_append_writes_text_verbatim_at_the_end`、
  `fs_append_neither_creates_files_nor_touches_protected_targets`、
  `fs_append_declares_one_write_effect_and_is_not_idempotent`。
- **验收**：新工具进 `registry()` 一份清单（不能出现第二份）——已达成（`tools.rs:956` 是唯一清单，
  `ui doctor` 从 `registry().len()` 取数，`docs/23` 由 `tools/status_doc.sh` 现算）；
  提示词里的工具段由 `registry()` 渲染，新工具随清单自动出现（`ui-core/src/prompt.rs:492` 起的
  测试就是用 `registry()` 断言的）；越界与受保护目录的策略测试各一条——已在上面第二条测试里覆盖。

### F3 · 未恢复的写失败可以"体面收工"（P0，**本批已实现并提交在 `fix/0.3.1-edit-recovery`，未推送**）

- **现象**：`ui-core/src/agent.rs:1330`（main `bd2d02b`；本批里"无工具调用即收工"那一句挪到了 `:1438`）——本轮模型不再调工具就直接 `finish(turn, "done")`。
  于是"编辑失败 → 直接给最终答案"在账本里是 `done`，CLI 退出码 0，评测把它记成
  "跑完了但没改"（E2 的 28 条）。
- **已实现**（E10/E11）：按目标真实路径记 `pending_writes`；首次失败注入一条可操作的
  恢复提示（`write_recovery_note`，按错误前缀分派）；同路径任一写工具成功后清除；
  模型仍要结束时只额外提醒一次；仍未恢复则以 `turn/end reason = "write_failed"` 结束，
  `ui run` 返回非零。拒绝类错误（策略拒绝 / 用户拒绝 / 审批不可用 / DENIED）**不触发**恢复，
  也不能靠换个工具绕过边界——`recoverable_write_failure` 只认稳定前缀，不用 `contains`，
  并有专门单测钉住（E10 第 4 个测试）。
- **本批补的两处缺口**：①恢复过程以前只在 `tool/request` 里留间接痕迹，现在每步都记具名事件
  `write/recovery`（`stage = prompted|repeat|recovered|unrecovered`，带 `turn/callId/tool/pending`），
  `ui replay` 有一行人话（`render.rs` 的 `control_plane_events_are_not_silent_rows` 钉住）；
  事件**只带 callId 不带路径**——路径已经在 `tool/start` 里记过，重复一份等于多开一个外泄面。
  ②`fs_append` 加入写工具集合，`recoverable_write_failure` 的前缀表同步补
  "缺少参数 `text` / 参数 `old` 不能为空 / 打开文件失败"。钉住的测试：
  `write_recovery_stages_are_journaled`（prompted→recovered 两阶段 + 无路径字段）、
  `an_unrecovered_edit_failure_exits_nonzero`（rc=1 + 文件未改 + `reason=write_failed`）。
- **待办**：`docs/23` 已随 `tools/status_doc.sh` 重刷；剩下的只有发布动作本身——
  按 D1 定版本号 → 推 main → CI 绿 → `tools/tag.sh`（推送与 tag 需要明确授权）。
- **决策点 D1（要你拍）**：按 `docs/34-versioning.md` §2.1 自己定的规则，
  **"CLI 语义"变更属于 `0.MINOR`**。新增 `write_failed` 这个 `turn/end.reason`
  加上退出码从 0 变 1，是外部可见的语义变更。所以：
  - **A（建议）**：这批按 **`0.4.0`** 出，在 CHANGELOG 写"不兼容"小节。理由和打 1.0 被撤回时
    一样——版本号要说真话，且 `tools/tag.sh` 的精神是"规则要被工具执行"。
    代价：0.4.0 提前了，原计划的"记忆/会话/前端"排到 0.5。
  - B：仍叫 0.3.1，论点是"原行为把失败记成成功，本就是 bug"。代价：与 §2.1 字面冲突，
    需要在 `docs/34` 里写一段豁免理由，否则就是"感觉差不多了"的另一种形式。
  - C：拆开——只发 F1/F2/F4（纯兼容修复）作 0.3.1，把 F3 留给 0.4.0。代价：恢复闭环的
    价值主要就在 F3 的收口，拆了等于白做一半。

### F3b · 零写操作直接收工（P0，**本批已实现 `ui run --require-write`，未推送**）

- **现象**：0.3.1 复测 38/40 modify 失败，其中 30 个是"模型没写文件却 done / changed=0"。
  F3 只覆盖"尝试写失败"：`pending_writes` 为空时，无工具调用的回复仍然直接
  `finish(turn, "done")`，CLI 退 0。
- **已实现**：显式 `ui run --require-write` 时，内核按**成功的 `fs.write` 效果**记录本轮
  是否真的写过（策略拒绝 / 用户拒绝 / 审批不可用 / 执行失败都不算；`proc.exec` 只声明
  "要不要执行"，不冒充文件写）。模型准备结束时若零成功写，注入一次"任务要求修改，但
  本轮没有任何成功写操作；请使用 fs_append/fs_write/fs_edit"，给一次继续机会；仍未写则
  以 `turn/end.reason = "write_required"` 结束、`ui run` 退非零。审计事件 `write/required`
  只有 `turn` / `stage`（`prompted|unmet`），不重复路径。
- **边界**：默认关，读-only 任务与 chat/TUI/worker、F1/F2/F3 恢复路径都不变；拒绝与审批
  不可用不会因为开了这个开关被绕过，只是不再把"没写"记成 `done`。
- **钉住的测试**：内核 4 条（默认不要求写 + 只读不误伤 / 零写提示一次后 `write_required` /
  失败后 `fs_append` 成功照常 done / 策略拒绝不算成功），CLI 端到端 3 条（默认退 0 /
  零写退 1 + reason / 写成功退 0）。
- **版本**：`write_required` 是新的 `turn/end.reason` 加退出码语义，按 `docs/34` §2.1
  仍需 `0.MINOR`；本批按要求不改版本号（仍 0.3.1），留给父代理决定。

### F4 · 提示层没有任何编辑纪律（P2，成本最低，**本批已实现**）

- **证据**：`grep -rn "精确原文" ui-core/src ui-cli/src` 只命中 `tools.rs` 一处
  （工具 summary 本身）；快照里没有"先读后改""插入用 append"这类约束。
- **修法**：在工具清单渲染处（`registry()` 的 summary 文案）把 `fs_edit` 写成
  "替换文件里一处**刚读到的**精确原文；插入请用 `fs_append`"。一句文案，不动契约、
  不改事件格式，也不给模型加隐形 token。
- **已实现**：`fs_edit` 的 summary 改为"替换文件里一处刚读到的精确原文；新增内容请用
  fs_append"，`fs_append` 自己的 summary 写明"原样追加、不补换行、新建用 fs_write"；
  两条都在 `registry()` 里，随提示词一起进快照。
- **验收**：`tools/verify_docs.sh` 的引用检查过——**86/86**（含 `cite "tools.rs:956" "pub fn registry"`，
  锚点已随本批位移）；快照 token 计数的变化在第 2 轮复测时一并进 `docs/31` 口径，
  没有实测数字之前不在这里编一个。

### F5 · 评测不留 run 级 journal，失败无法复盘（P1，**本批已实现**）

- **证据**：E8——120 次 run 的 journal 在链校验后随 workspace 一起清了；本地只剩
  report/manifest/stdout（4 行）。
- **后果**：现在这份归因只能停在"聚合计数"（E3/E4）。**"模型当时写的 `old` 到底是什么、
  它有没有 `fs_read` 过那个文件"这两个问题答不出来**，而这正是 F1/F2 的设计输入。
  下一轮改完要证明"改好了"，也必须有可对比的 per-run 轨迹。
- **修法**（原计划）：runner 在每个任务结束时（工作区清理**之前**）把 `journal.jsonl` 的脱敏副本
  和 `changes.diff` 落到 `runs/<repo>/<task>/`，并在 `run-manifest.json` 里记 SHA-256；
  体积按 120 任务估在 20–40 MB，可接受。原始 workspace 仍可清（隐私边界不变）。
- **已实现**（E14）：
  1. `tools/bench_repos.py` 在 `run_task()` 收尾、工作区清理之前调用 `archive_task_evidence()`：
     journal 逐行过 `redact()` 再写盘（二次脱敏；规则要求 `key:`/`key =` 形状，JSON 键后跟引号
     不会误伤），`changes.diff` 由 `git -C <workspace> diff HEAD` 生成、同样过脱敏，
     新增文件补合成 diff（二进制与超大文件给标记而不是正文）；journal 上限 16 MiB、
     diff 上限 1 MiB，超限截断并记 `truncated`。
  2. 布局 `archive/<repo>/<NN>-<task>/attempt-N/{journal.jsonl, changes.diff, archive.json}`；
     `run-manifest.json` 的 `files` 追加每个归档文件的 SHA-256（`archive` 段给出文件数与布局），
     并写 `SHA256SUMS` 供 `sha256sum -c`。
  3. **归档失败即任务失败**：证据写不出、manifest 对不上都进 `failures`，不做"静默跳过"；
     本次 run 根本没有 journal 时记 `archived: false` + 原因，不算失败但必须可见。
  4. 顺手修掉一个真实缺陷：`tools/env.sh` 在 linked worktree 里导出的 `GIT_DIR`/`GIT_WORK_TREE`
     会让 `git -C <workspace>` 读到错误的仓库（写第一版自测时就踩中），`git_env()` 统一剥离后再调 git。
- **钉住的测试**：`tools/test_bench_archive.py`（journal 脱敏 + 截断、diff 内容与脱敏、
  非 git 回退、manifest 指纹与 `SHA256SUMS` 一致性）；`verify_bench_repos.sh` 三条新断言——
  "报告行指向归档目录（evidence.dir）"/"任务证据落在 archive/<repo>/<NN>-<task>/attempt-1/"/
  "归档指纹进 run-manifest.json，SHA256SUMS 与磁盘一致"；`tools/debug.sh` 新增第 58 项门禁。
- **验收**：`sha256sum -c` 部分**已由自测与门禁覆盖**；"用 `ui replay <归档 journal>` 复盘
  任意失败任务"要等 2.2 复测产出真实归档后才能演示——已记为 2.2 的出口判据。
- **顺带记一笔**：正式编排脚本 `run_final_bench.py` 目前仍躺在未入库的 `out/bench/…` 下，
  复测要可复现，2.2 时要么入库、要么在 `docs/56` 记下它的来源与指纹。

### F6 · 步数与 token 的浪费是 F1 的下游症状（P2）

- **证据**：E5/E7——axios-m01 烧 113 815 tokens / 24 calls 撞 `step_budget`；
  全部 120 任务均值 20.8k tokens；`json-c-m02` 43 calls 仍 changed 0。
- **判断**：不建议动 `max_steps`（评测口径要可比，见 `docs/10-bench.md`），也不建议
  加"两次失败就中止"这种硬闸——那是拿评测指标换表面整洁。F1+F2+F4 落地后先看复测数字，
  再决定要不要做早停。
- **验收**：复测的 `tokens/成功任务` 与 `toolCalls/成功任务` 两个比值进入
  `docs/56-real-repos.md` 的对照表。

### F7 · 1.0 的门禁不在代码里（P1，但需要你的动作，不是我的）

- **G2（契约冻结 ≥ 30 天）**：`v0.3.0` 打在 2026-12-01 → 最早 2026-12-31 之后才可能谈 1.0；
  期间只能有修复。D1 选 A 的话时钟自然从新 tag 重算。
- **G4（≥ 3 个外部使用者）**：目前 **0**。这不是代码能补的，是"有人真的在用"。
  可做的：GitHub Release（带 `dist/*.tar.gz` + sha256）、3 分钟 quickstart 动图、
  一份"拿别人的仓库跑一次"的最小教程、把评测脚本讲清楚。要不要做、投多少时间，请你定优先级。
- **G3（真实多仓库评测）**：已完成（10 × 120，`docs/56`）——但**结果本身说明"能用"还不成立**，
  G3 的"满足"要看 F1–F4 修完后的复测。
- **G1/G6（安全）**：遗留边界仍是 docs/23 §仍未解决 那几项：硬链接同 inode 别名、
  Windows 无读侧对等、脱敏是模式匹配。见 F8。

### F8 · 隐私与安全边界的剩余三项（中）

按"能验证的程度"排，不按听起来的重要程度排：

1. **硬链接别名**（Linux，可做，成本中）：读侧最小根按路径遮住隐私项，同 inode 的另一条
   路径绕过。修法：`readjail` 建根时对隐私集合记 `(st_dev, st_ino)`，绑定/打开时按 inode
   二次判定，并让 `effect/observed` 留下证据。**做完才能把 docs/23 那句"硬链接别名不在
   路径防护范围"删掉**——没做完就不删。
2. **Windows 读侧对等**（成本高，建议 0.5）：至少先做路径遮罩 + ACL 级写限制，
   明确不宣称与 Landlock 等价。
3. **无密钥形状的机密**（**建议维持"已知限制 + 事后扫描"**）：加熵检测会把正常代码大量
   误判成密钥，代价是把可用文本变成 `***`；`ui secrets` 事后能扫出来这条已经成立。
   把"不做什么"写清楚，比做一个会误杀的脱敏器更可信。

### F9 · 会话与记忆的产品性缺口（中）

- 会话缺删除/搜索/分页（docs/23 记 85%）；记忆缺语义排序与冲突仲裁（docs/30）。
- 这两项影响"日常好用"，不影响"能不能信"，排在编辑闭环之后。

### F10 · 前端：原型已定，落地决策未定（中，需要你拍）

- 现状：`out/ui-workbench-prototype.html`（精密仪器风、控制台为默认布局、UU 保持状态指示）
  已做过头程验证与截图；但 `ui-cli/assets/` 里还压着**未提交**的双皮改动
  （`chat.html`、`admin.html`、`viewer.html`），0.3.0 发布时**刻意排除**在证据之外。
- **决策点 D2**：三选一 ——
  A（建议）：先把原型迁移进 `chat.html` 的**独立分支**，迁移时过 `verify_web_leak.sh`
  那道同门脱敏；现有双皮改动作为实验留在 `out/`，不进主线。
  B：先把双皮提交，原型稍后合并。
  C：丢弃 `ui-cli/assets` 改动，只保留原型。
  任何一条都不许混进版本发布的证据链（`docs/23` 的硬指标必须仍能被脚本复现）。

---

## 3. 排期：三轮，每轮一个可验证出口

### 第 1 轮 —— 编辑闭环（对应 F1–F4，出口 = 一个 tag）

| 步 | 做什么 | 出口判据 | 状态 |
|---|---|---|---|
| 1.1 | 评审 worktree 里的未提交改动（`agent.rs`/`tools.rs`/集成测试/`docs/02` §10） | 逐条 diff 过；确认 `write_failure_key` 的符号链接折叠语义、`pending_writes` 清除条件与"拒绝不绕过"三条不变量都有测试钉住 | **已过**：符号链接父目录 → `a_write_through_a_real_path_recovers_a_symlink_parent_alias`；清除条件 → `recovers_from_a_write_failure_and_completes` + `write_recovery_stages_are_journaled`；拒绝不绕过 → `denied_writes_do_not_trigger_recovery` + `a_missing_path_is_denied_before_recovery` + `write_failure_classifier_uses_stable_prefixes_only`。`ui apply --rollback` 的语义既有 `ui-cli/tests/apply_txn.rs` 已覆盖（含"apply 之后的用户改动不被回滚覆盖"），无需再补 |
| 1.2 | 补 F1 的两种回执形状 + F2 `fs_append` + F4 文案 | 新增单测 ≥ 6 条（0 次 / 多次带行号 / append 越界 / append 受保护 / 回执不含正文） | **已完成**：+14 条单测（`tools.rs` 7：回执三种形状 + 不可读 vs 不存在 + `fs_append` 三条；`agent.rs` 7：恢复四态 + 记账 + 分类器 + 符号链接父目录）+ 1 条 CLI 集成测试；另在 `render.rs` 的门禁测试里加了 `prompted`/`unrecovered` 两行断言 |
| 1.3 | `cargo test`（WSL）+ `bash tools/debug.sh` 57 项 + `bash tools/verify_docs.sh` | 全绿；测试数与门禁数进 `tools/status_doc.sh` 产物 | **全绿**：499 tests、门禁 **57/57**（exit 0）、`verify_docs` 86/86；`docs/23` 已重刷（25590+18067 行 / 499 / 14 工具 / 61 篇 / 57 门禁） |
| 1.4 | 按 D1 定版本号，提交 → 推 main → CI 绿 → `tools/tag.sh` | tag 指向已推送且 CI passing 的提交 | **已提交并 rebase 到 `bd2d02b`（7 个 commit，本地未推送）**；版本号仍 0.3.1——**待你拍 D1** 后再决定是提到 0.4.0 还是留 0.3.1，推送与 tag 需要你点头 |

### 第 2 轮 —— 复测与证据保留（对应 F5/F6，出口 = 一份对比表）

| 步 | 做什么 | 出口判据 | 状态 |
|---|---|---|---|
| 2.1 | runner 任务级归档（F5）：脱敏 journal、`changes.diff`、manifest 指纹与 `SHA256SUMS` | 自测与门禁断言全绿；缺失/失败必须显形 | **已完成**：`tools/test_bench_archive.py` PASS；`verify_bench_repos.sh` **29/29**；门禁新增第 58 项（E14）。编排脚本仍未入库，见 F5 末尾 |
| 2.2 | 冻结**新版**二进制（沿用 0.3.0 的冻结协议与证据目录结构），配**同一任务集指纹**重跑 40 个 modify 任务（只读 80 个不重跑，省一半算力） | 任意一个失败任务能用 `ui replay <归档 journal>` 打出当时那一步的 `old`；`sha256sum -c` 全过 | 待跑：需要冻结新版 RC 与 provider 环境（同机同 provider 才可比） |
| 2.3 | 在 `docs/56-real-repos.md` 补 0.3.0 vs 新版对照表 | 目标数字如实对照，不达标就写不达标 | 待 2.2 |

**这轮的预设目标（写下来，跑完对答案，不达标就如实写不达标）**：
`noCodeChange` 28 → ≤ 14；modify 成功 4 → ≥ 12；`editErrors` 里"没找到"11 → ≤ 4。
这是**目标**，不是承诺，也不是模型能力分数——同机同 provider 才可比。

### 第 3 轮 —— 信任面与产品面（对应 F8/F9/F10 + G4）

硬链接 inode 判定 → 会话 CRUD → 记忆检索仲裁 → 前端迁移（D2）→ GitHub Release 与
quickstart 材料（G4）。逐项对应 `docs/23` 的分项完成度，改一项就重算一项。

---

## 4. 1.0 准入条件现状（逐条对着 `docs/34` §3）

| # | 条件 | 现状 | 还差什么 |
|---|---|---|---|
| G1 | 无已知 P0/P1 安全缺陷 | 部分：P0 已闭，遗留 3 项边界（F8） | 硬链接别名闭合，或写成"已接受风险 + 理由" |
| G2 | 契约冻结 ≥ 30 天 | **不满足**（0.4.0 之后重算） | 时间，且期间只有修复 |
| G3 | 真实多仓库评测 | 已跑，但**结果不合格**（modify 4/40） | 第 2 轮复测过预设目标 |
| G4 | ≥ 3 个外部使用者 | **0** | 需要推广与真实反馈，代码补不了 |
| G5 | 双平台实机验证 | Linux 全绿；Windows 交叉 + 实机 Job Object 在 CI | MSVC 一次实机门禁（CI 只有 mingw + windows-latest 冒烟） |
| G6 | 第三方安全复核 | 有一次（`docs/33` 那轮），结论后又有 P1 修复 | 复测后请同一评审走一遍，或换人 |
| G7 | 记忆/知识 P2 | 部分在，缺语义排序与仲裁 | 第 3 轮，或明确移出 1.0 |
| G8 | 文档与代码零失步 | `bash tools/verify_docs.sh` 实测 **86/86**（含本文件与 `tools.rs:956` 新锚点）；`docs/23` 已随 `tools/status_doc.sh` 重刷：499 测试 / 14 工具 / 61 篇 / **58 门禁** | 本批在 linked worktree 里曾报"文档引用了不入库的脚本"——那是 `git ls-files` 读不懂 Windows 形式的 `gitdir:`，已由 `tools/env.sh` 统一翻译修掉，不需要再手工导出 `GIT_DIR` |

**G4 和 G2 是日历与人的问题，不是工程问题。**在这两条闭合之前，`tools/tag.sh` 会一直
拒绝 `v1.*`——这正是它存在的意义。

---

## 5. 明确不做

不做熵检测式脱敏（误杀换来的"安全"不可信，见 F8.3）；不做 `max_steps` 调参来掩盖
F1（先修原因再谈预算）；不加第三方依赖（零依赖是内核的前提性约束）；不改事件格式来
"顺手优化"（那是 `0.MINOR` 的决定，得单独走）；不给 0.3.0 的证据链补任何后见之明的
措辞——评测里的 37 次失败会一直留在 `docs/56` 和 `docs/23`，**改好了再改数字**。

---

## 6. 执行约定

- 0.3.1/0.4 的编辑闭环只在 `fix/0.3.1-edit-recovery` 线完成后并入 main，**不得回写
  0.3.0 的任何证据文档**（`docs/23`、`docs/48`、`docs/56` 的 0.3.0 段属冻结状态）。
- 版本发布的提交只含文档与代码本身；`ui-cli/assets` 的未提交改动继续隔离（D2 决定去留）。
- 提交在 Windows 侧做（行尾视图干净），推送与打 tag 在 WSL 侧做（凭据在那边），
  tag 必须 `== 远端 main` 且 CI passing（`tools/tag.sh` 已强制）。
- **WSL 里跑 linked worktree 的三条硬规矩**（本批踩过，代价是差点丢掉整批改动）：
  ①任何脚本都不许在 linked worktree 里执行全局 `git worktree prune`——WSL 读不懂
  `.git` 文件里那条 `gitdir: X:/...`，会把本 worktree 的 `.git/worktrees/<id>/` 当孤儿删掉，
  工作树文件还在但仓库身份、HEAD、index 一起没了（复原办法：手工写回 `HEAD`/`commondir`/`gitdir`
  三个文件 + `git read-tree HEAD`）。②依赖 `git ls-files`/`git rev-parse` 的守卫要先过
  `tools/env.sh` 的 Windows 路径翻译，否则报的是**环境红**，会被误读成代码坏了。
  `tools/verify_head_clean.sh` 因此在 linked worktree 里改走 `git archive` 导出——
  与其"跳过并算通过"，不如换一条同样能证伪的路。③自己临时写的采集脚本不许绕开
  `tools/env.sh`：`bash mycheck.sh` 是非登录 shell，拿到的是 apt 的 cargo 1.75，
  它会因 `Cargo.lock` v4 直接报错（本批第一次跑就是这条，TEST 步红了但不是代码红），
  rustup 的 `~/.cargo/bin` 由 `env.sh` 前置进 PATH——要么 source 它，要么用登录 shell。
- 每轮结束重跑 `tools/status_doc.sh` 与 `tools/changelog.sh`，数字由脚本来，不由我来。
