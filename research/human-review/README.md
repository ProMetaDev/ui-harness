# Human validity review packet

目标：对 20 条 agent benchmark 任务做独立的人类 validity 复核，和已有的
LLM-assisted 复核做一致性比较。

## 你需要找的人

- 2 名 reviewer；
- 不需要是论文作者；
- 熟悉 Python / JavaScript / Rust / C 中任意一种即可；
- 每人 45–60 分钟。

## 包内容

```text
packet/
  task-validity-rubric.md
  review_form.csv
  tasks/<20 个任务>.md
```

每个任务文件包含：

- prompt；
- expect JSON；
- 实际 check 源码。

## 操作步骤

1. 每个 reviewer 独立完成，不要互相讨论；
2. 打开 `packet/tasks/` 中 20 个任务；
3. 对照 prompt 与 check，填 `packet/review_form.csv`；
4. 不要打开 `research/data/task_validity_reviewed.csv`，避免被已有 LLM 标注影响；
5. 填完另存为：

```text
review_form_<reviewer-name>.csv
```

6. 把两个 CSV 发回。

## 每个任务要填什么

V1–V6 使用：

```text
pass / concern / fail / not_audited
```

- **V1 规格-检查一致**：check 断言是否就是 prompt 要求的行为；
- **V2 验收条件可见**：回答格式/额外文件/最少字数是否在 prompt 里说清；
- **V3 环境可复现**：编译器/解释器/feature/`/proc` 依赖是否明确；
- **V4 预算充足**：任务级 step/token 预算是否合理；
- **V5 工作区卫生**：是否要求不留额外文件；
- **V6 重复稳定性**：同一任务多次运行是否稳定。

`label` 只能填：

```text
valid
valid_with_caveat
unstable
invalid
```

规则：

- V1 = fail → `invalid`；
- V6 = fail → `unstable`；
- 其他有 concern → `valid_with_caveat`；
- 全 pass → `valid`。

`evidence` 写一句具体依据，例如：

```text
prompt 说空串返回 ""，check 断言 ''，冲突
```

`confidence` 填 1–5。

## 边界

- 只读，不要执行 check；
- 不要修改任务文件；
- 不要看已有 LLM 标注；
- 不确定就填 `concern`，并在 evidence 里写原因。

## 结果用途

- 计算两名人类 reviewer 的 Cohen's kappa；
- 计算人类 vs LLM-assisted 的一致率；
- 论文里只报告聚合结果，不公开 reviewer 姓名。

## 预计时间

```text
20 个任务 × 2–3 分钟 ≈ 45–60 分钟
```
