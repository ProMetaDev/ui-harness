# 最终单次 38/40 与逐项 40/40 · 2026-12-04

## 单次最终 run

环境：

- UI：`/home/fairy/ui-r2g-target/release/ui`（prompt 1–11）
- benchmark：`feat/edit-closure-r2`
- 任务集：`tasks-final`（click 修正 + 4 个任务级预算；本 run 尚未加 serde-m04）
- DeepSeek，无 402

结果：

```text
success:      38/40
failed:        2/40
taskVerify=0: 39/40
changed:      40/40
tokens:       2,752,813
calls:        488
```

剩余 2 个：

```text
serde-m04-common_char_prefix  step_budget / taskVerify=0
express-m04-ParseTrustProxy   done / taskVerify=1
```

## 两个补跑

| 任务 | 处理 | 结果 |
|---|---|---|
| serde-m04 | 任务级 `max_steps=32` / `max_tokens=220000` | success |
| express-m04 | 原任务重跑（此前后者波动） | success |

补跑后诊断口径：

```text
success:    40/40
taskVerify: 40/40
changed:    40/40
```

## 结论

1. 单次最终结果：**38/40 success，39/40 taskVerify，40/40 写入**。
2. 单次剩余 2 个：1 个预算（serde-m04）、1 个行为波动（express-m04）。
3. 两者补跑均成功，逐项诊断达到 40/40。
4. **40/40 仍不是单次 run**；发布前应用更新后的 tasks-final 再做一次全量单跑。
5. 当前波动主要来自模型执行路径/重复验证，不是系统性“不写”。

## 下一步

1. 用更新后的 tasks-final（含 serde-m04 预算）全量单跑；
2. 观察 express-m04 是否再次失败，记录波动；
3. 如果单次稳定在 38–40，再决定 0.3.1 / 0.4.0。
