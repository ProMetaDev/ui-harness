# Full human validity review protocol

> 目标：让 2–3 名独立开发者对全部 40 条任务做 V1–V6 validity 判断，
> 与 LLM-assisted 结果比较，并给出 inter-rater agreement。

## 0. 先明确

这是 **check 代码评审**，不是“读中文点选项”。

- 评审者必须能读 Python / JavaScript / Rust / C 中的至少一种；
- 每人约 **2–3 小时**；
- 不需要运行 check，也不需要跑模型；
- 只看 prompt + expect + check 源码，不看模型输出、不看 LLM 标签。

如果找不到这样的人，就不要声称做过 full human validity review。  
当前 5-case 网页只能算 **human clarity pilot**。

## 1. 人员

```text
Reviewer A
Reviewer B
Adjudicator C（只在分歧时介入）
```

- A/B 独立评分，不讨论；
- C 不参与初评，只裁决 A/B 不一致的条目；
- 记录每个人的语言/经验，但论文匿名。

## 2. 材料

`full-packet.zip`：

```text
full-packet/
  rubric.md
  review_form_full.csv
  tasks/<40 个任务>.md
```

每个任务文件包含：

- prompt；
- expect JSON；
- check 源码。

**不要**给 reviewer：

- `task_validity_reviewed.csv`；
- LLM labels；
- 论文假设/预期结论；
- 模型运行结果。

## 3. 盲法与顺序

- 任务随机排序（至少每位 reviewer 的顺序不同）；
- 不显示 LLM 标签；
- 不告诉 reviewer 哪些任务“应该”有问题；
- reviewer 之间不讨论；
- 不把 9 条非 valid 的名单提前给他们。

## 4. 校准

正式评审前 15 分钟：

1. 读 `rubric.md`；
2. 一起做 2 个 **不在 40 条里** 的示例；
3. 明确 V1/V2 的边界；
4. 之后独立评审，不再讨论。

校准示例不要用 click-m01 等目标任务，避免泄题。

## 5. 评审维度

每条填：

```text
V1 spec-check consistency
V2 answer visibility
V3 environment reproducibility
V4 budget sufficiency
V5 workspace hygiene
V6 stability
label
evidence
confidence (1–5)
time_min
```

值：

```text
pass / concern / fail / not_audited
```

`label`：

```text
valid
valid_with_caveat
unstable
invalid
```

判定：

- V1 = fail → `invalid`；
- V6 = fail → `unstable`；
- 其他 concern → `valid_with_caveat`；
- 全 pass → `valid`。

`evidence` 必须引用具体 prompt/check 行，不能只写“感觉不对”。

## 6. 分歧处理

A/B 的 `label` 不一致：

1. 记录双方 evidence；
2. C 独立看该任务；
3. C 给最终 label；
4. 记录最终裁决理由；
5. 不允许 A/B 事后改分。

V1–V6 的分项分歧不需要全部裁决；只裁决 label 和 V1。

## 7. 统计

### 人类-人类

- 2 人：Cohen's kappa（label；V1 binary）；
- 3 人：Fleiss' kappa；
- 同时报 raw agreement；
- 95% bootstrap CI；
- 混淆矩阵。

### 人类-LLM

- 以人类多数/裁决结果为参考；
- 计算 agreement、kappa；
- 列出所有 disagreement 任务。

### 解释

```text
kappa < 0.4   poor
0.4–0.6       moderate
0.6–0.8       substantial
> 0.8         almost perfect
```

如果 kappa 很低，论文里必须写“human labels did not converge”，不能把它包装成 ground truth。

## 8. 时间线

```text
Day 1  发 packet + 15min 校准
Day 2–3 各自评审 40 条（2–3h）
Day 4  adjudication + 统计
Day 5 写回论文
```

## 9. 论文写法

```text
Two developers (A/B) independently reviewed all 40 tasks with a
six-dimension rubric. A third adjudicated label disagreements.
We report raw agreement, Cohen's kappa, and human–LLM agreement.
```

不要写：

```text
human-verified validity
```

除非真的完成了上述流程。

## 10. 最低可接受版本

如果只能找到 1 人：

- 做 40 条，称 `single-expert review`；
- 不计算 human-human kappa；
- 仍可与 LLM 比较 agreement；
- 论文明确写 single reviewer。

如果只能找到 2 人但时间有限：

- 做 20 条共同子集；
- 称 `pilot`，不称 full review。
