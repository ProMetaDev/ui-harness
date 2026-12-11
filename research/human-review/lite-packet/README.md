# Lite human validity review（10 条，15–20 分钟）

目标：对 10 条任务做独立的人类 validity 判断，作为 LLM-assisted 复核的 pilot。

## 只需要做 3 件事

打开 `tasks/` 里的 10 个任务，每个任务看：

- prompt；
- expect JSON；
- check 源码。

然后填 `review_form_lite.csv`：

```text
decision: valid / caveat / invalid
reason:   一句理由
confidence: 1–3
```

## decision 怎么选

```text
valid    prompt 忠实实现应该能通过 check，任务公平
caveat   任务大体可做，但存在预算、环境、隐藏要求等保留
invalid  prompt 忠实实现会失败，或 prompt 与 check 明确矛盾
```

不确定时选 `caveat`，并在 reason 里写原因。

## 规则

- 独立完成，不讨论；
- 只读，不执行 check；
- 不要看 `task_validity_reviewed.csv`；
- 10 条任务都填；
- 另存为 `review_form_lite_<name>.csv`。

## 时间

```text
10 条 × 1–2 分钟 ≈ 15–20 分钟
```

## 用途

- 两名 reviewer 的 Cohen's kappa；
- 人类 vs LLM 的一致率；
- 论文里写 human pilot，不冒充完整人类评审。
