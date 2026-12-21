# 82 · G3 跨文件真实缺陷评测协议

> 状态：待执行。目标不是再跑一次已有 10 仓库问答集，而是验证模型在**真实多文件缺陷**上的定位、修改和回归测试能力。

## 目标

回答三个问题：

1. 在通用系统提示词下，单模型能否跨文件定位并修复真实 bug？
2. `--fusion` 是否提高通过率，代价是多少分角色 token？
3. `ui index` 与现有检索/编辑闭环对跨文件任务是否有可重复收益？

## 仓库与任务

- 复用已有 10 个真实仓库作为基础：`ripgrep`、`serde`、`flask`、`requests`、`axios`、`express`、`jq`、`json-c`、`cJSON`、`click`。
- 每个仓库增加 1～3 个跨文件缺陷任务，总计至少 10 个任务。
- 任务必须是真实的 Issue / Bug 修复，而不是预设单文件插入题。
- 任务至少满足以下之一：
  - 修复提交跨两个或更多源文件；
  - 根因和调用点不在同一文件；
  - 需要理解测试、配置或 CLI 入口才能修复。
- 任务 prompt 不写：
  - 目标文件路径；
  - 起止标记；
  - 函数签名；
  - 评测脚本格式要求；
  - 修复提交 diff。
- 评测侧固定：
  - 仓库 commit；
  - 修复参考 commit；
  - 初始测试结果；
  - 验收测试命令。
- 若原仓库没有可失败的回归测试，评测侧在 prompt 任务之外加隐藏测试，但不能把隐藏测试内容放入任务 prompt。

## 运行矩阵

至少跑两组：

```text
A: 单模型，通用提示词
B: --fusion，通用提示词
```

可选第三组：

```text
C: 单模型 + 预建 ui index
```

要求：

- 同一仓库、同一 commit、同一任务、同一 provider；
- 统一 timeout、max steps、max tokens；
- 每组记录失败退出码和未完成 turn；
- 不把 `--require-write` 失败算成“通过”，单独列为 `write_required`；
- 不把 mock/scripted 结果混入真实模型结果。

## 指标

每个任务记录：

```text
repo, task_id, base_commit, fix_commit
provider/model, group(A/B/C), repeat
run_rc, verify_rc, outcome, duration
steps, tool_calls, tokens_total, tokens_by_role
changed_files, diff_lines
repo_test_command, repo_test_rc
answer_claims_success, hidden_test_passed
failure_category
```

聚合指标：

- 任务通过率；
- 仓库测试通过率；
- 首次定位正确率；
- 平均/中位步数与 token；
- planner/executor/reviewer 分角色成本；
- 失败类型：定位错误、改错文件、未运行测试、测试环境失败、预算耗尽、误报完成；
- `fusion` 的净收益：通过率增量 ÷ 额外 token/成本。

## 执行流程

1. 准备仓库清单与 commit，写入不可变的 `bench/g3/repos.json`。
2. 为每个任务写 `tasks.json`，同时保存 issue 链接、修复 commit、验收命令。
3. 用 dry-run 验证仓库、任务和测试命令可执行。
4. 用真实 provider 跑 A 组，再跑 B 组。
5. 每次运行保留 `report.json`、`report.md`、journal、diff、失败日志。
6. 汇总到 `bench/results/YYYY-MM-DD-g3-0.5.13.md`。
7. 由独立于运行的人复核通过/失败归类，不只看模型自述。

## 验收与边界

- 通过必须由仓库测试或隐藏回归测试判定，不由模型回答判定；
- 报告必须能重跑，并写明模型、provider 配置摘要、commit 和命令；
- 不声称“审计证明语义正确”；
- 不把 10 仓库问答集的 40/40 或旧任务结果直接当成 G3 结论；
- 样本量不足时只报告 pilot，不报告总体成功率。

## 当前状态

- 代码已具备：`tools/bench_repos.py`、真实仓库 schema、journal/diff 归档。
- 已完成：Flask IPv6 单任务 pilot；GPT Astra 6.3 修复并通过隐藏回归测试。详见
  `bench/results/2026-12-20-g3-pilot.md`。
- 尚未具备：本轮至少 10 个跨文件任务、单模型/`--fusion` 对照、固定 commit/验收测试汇总。
- 该协议本身不是 1.0 证据；只有完成 10 任务运行并归档结果后才能关闭 G3 的证据缺口。
