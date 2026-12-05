# Task validity rubric

用于审计 40 个 modify 任务：**失败到底是代码失败，还是任务/验证器失败？**

每条任务按 6 个维度标注。每个维度只能是 `pass` / `concern` / `fail` / `n/a`，
并附证据（prompt 行、check 行、run id）。

## V1 · 规格-检查一致

- prompt 要求的行为与 check 的断言一致；
- 不存在“prompt 说 A，check 要 B”。

已知反例：

```text
click-m01-shell_quote
prompt: 空串返回 ""
check:  assert ui_rc_shell_quote("") == "''"
=> fail
```

## V2 · 验收条件可见

- `expect.answer_contains` / `answer_min_chars` / `no_extra_changes`
  在 prompt 中是否明确；
- 如果代码正确但回答格式失败，是否应该算任务失败？

建议：

- 代码验收与回答验收分栏报告；
- 或者把回答要求写进 prompt。

## V3 · 环境可复现

- check 依赖的编译器/运行时是否声明；
- 是否依赖 feature、`/proc`、默认工具链、网络、外部服务；
- 同一 check 在干净环境是否能稳定跑。

已知风险：

- Rust 任务在无 feature 环境下编译；
- `/proc` 缺失导致 cargo/rustc 失败；
- 容器/沙箱里 Python/Node 版本不同。

## V4 · 预算充足

- 任务的 `max_steps` / `max_tokens` 是否足够完成“实现 + 验证”；
- 预算失败是否被错误归为代码失败。

建议：

- 任务级预算，而不是全局放大；
- 报告中单独列 `budget`，不要混入 success rate。

## V5 · 工作区卫生

- `no_extra_changes` 是否明确；
- 临时验证文件是否要求清理；
- 额外文件是否应判失败。

已知反例：

- 模型在工作区留 `.tmp_ui_rc_verify/`；
- 代码正确但 `changed=3`，任务 failed。

## V6 · 重复稳定性

- 同一任务三次运行是否稳定；
- 翻转任务是否与预算/清理/回答格式相关；
- 不能只报总体均值。

当前三次最终 run：

```text
35 stable pass
0 stable fail
5 flipped
```

## 标注表

`research/data/task_validity.csv` 目前是**静态元数据**（编译器、answer 检查、
额外文件、已知 click-m01 冲突），不是完整的人工 40 条结论。

下一步人工审计时，为每条任务补：

```text
V1..V6, evidence, reviewer, date
```

## 判定规则

任务级：

- `valid`：V1–V5 全 pass；
- `valid_with_caveat`：有 concern，但不影响判定；
- `invalid`：V1/V3/V4 任一项 fail；
- `unstable`：V6 翻转且无法用预算/清理解释。

run 级：

- 只有 `valid` 任务上的失败，才计入模型代码能力；
- `invalid` / `unstable` 任务单列，不混入总成功率。
