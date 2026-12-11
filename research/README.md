# The Checker Is Part of the Benchmark

## 研究问题

Agentic code-modification benchmark 里的“失败”经常被当成模型能力问题。  
我们检查另一个可能：**任务、验证器、预算和运行方差本身制造了多少失败？**

### RQ1

40 个 modify 任务里，有多少失败是任务/验证器问题，而不是代码实现问题？

### RQ2

同一个任务重复运行，task-level 结果翻转率是多少？总体成功率是否掩盖了任务级不稳定？

### RQ3

`--require-write` 把多少“静默完成但零修改”变成显式失败？

### RQ4

审计 bundle（journal/diff/verify/manifest）是否足以离线定位失败原因？

## 数据

`research/data/runs.csv`：240 条任务级 run，来自：

| dataset | 用途 |
|---|---|
| `qwen-r2-40` | qwen3 14B 对照 |
| `deepseek-r2b-40` | DeepSeek 早期 40 |
| `deepseek-final40-38` | 最终任务集，单次 38 |
| `deepseek-final-full-38` | 最终任务集，单次 38 |
| `deepseek-final-full2-37` | 最终任务集，单次 37 |
| `deepseek-final-full3-40` | 最终任务集，单次 40 |

数据由 `tools/research/inventory_runs.py` 从已有 `report.json` / `progress.json`
生成，不调用模型。

`research/data/task_table.csv`：40 个任务在三次最终 run 中的结果与稳定性。

`research/data/task_validity.csv`：任务/check 的静态元数据，包括编译器依赖、
answer 检查、额外文件约束和已知规格冲突。

## 初步结果

### 总体

| dataset | success | taskVerify | changed | silent | answer-only | budget |
|---|---:|---:|---:|---:|---:|---:|
| qwen-r2-40 | 0 | 0 | 12 | 13 | 0 | 2 |
| deepseek-r2b-40 | 23 | 29 | 38 | 0 | 6 | 6 |
| deepseek-final40-38 | 33 | 35 | 39 | 0 | 2 | 4 |
| deepseek-final-full-38 | 38 | 39 | 40 | 0 | 1 | 1 |
| deepseek-final-full2-37 | 37 | 40 | 40 | 0 | 3 | 2 |
| deepseek-final-full3-40 | 40 | 40 | 40 | 0 | 0 | 0 |

### 重复性

三次最终 run（38/37/40）：

```text
40 tasks
35 stable pass
0 stable fail
5 flipped
```

翻转任务：

```text
express-m04-ParseTrustProxy       [F, T, T]
requests-m01-unquote_filename     [T, F, T]
ripgrep-m01-parse_binary_size    [T, F, T]
serde-m02-json_escape            [T, F, T]
serde-m04-common_char_prefix     [F, T, T]
```

### 翻转任务重复 3 次

固定 0.4.0 + `tasks-final`；express/requests 追加到 5 次：

| task | success | taskVerify |
|---|---:|---:|
| express-m04 | 3/5 | 3/5 |
| requests-m01 | 3/5 | 3/5 |
| ripgrep-m01 | 3/3 | 3/3 |
| serde-m02 | 1/3 | 3/3 |
| serde-m04 | 3/3 | 3/3 |
| **total** | **13/19** | **15/19** |

serde-m02 的 2 次失败是 budget，不是代码检查失败。  
express/requests 各有 2/5 次真实代码失败。  
详细结果：`research/data/repeats_summary.md`、`repeats_extra.csv`。

### 10 个稳定任务 × 3 次

固定 0.4.0 + `tasks-final`：

```text
status:     26/30
taskVerify: 30/30
```

4 次失败全是 `step_budget`，**没有一次代码失败**。

`jq-m02`、`requests-m02`、`ripgrep-m02` 在重复中出现预算失败；
其中 `ripgrep-m02` 只有 1/3 success，但 3/3 taskVerify。

详细结果：`research/data/stable_repeats_summary.md`、`stable_repeats.csv`。

合计重复研究（19 + 30 = 49 runs）：

```text
status:     39/49
taskVerify: 45/49
```

### GPT-6-Astra 3 seeds

40 tasks × 3 seeds；raw 为 29/23/18，协议错误任务重试后合并：

```text
seed1: 33/40 strict, 37/40 taskVerify
seed2: 33/40 strict, 38/40 taskVerify
seed3: 34/40 strict, 39/40 taskVerify
total: 100/120 strict, 114/120 taskVerify
```

20 个 strict failure：

```text
7 model_error
6 write_required
6 done (expectation failed)
1 budget
```

只有 6/120 没过 code check，集中在 jq-m01 和 serde。

DeepSeek 三次完整 final run 为 115/120 strict、119/120 taskVerify。  
GPT-6 是重试 provider 错误后的结果；不能当完全受控排名，relay 不稳定记为限制。

文件：`research/data/gpt6_seed123_merged.csv`、`gpt6_clean40_all.csv`、
`gpt6_retry_protocol.csv`。

### v2 corrected set 与 provider 漂移

v2 三 seeds（DeepSeek）：

```text
status:      74/120
taskVerify: 113/120
```

同 provider 的 v1 控制组（1 seed）：

```text
status:      28/40
taskVerify: 38/40
```

历史 v1 三次 final run 是 115/120、119/120。  
所以 v2 的下降主要来自 **provider/模型会话漂移**，不能归因于 correction；
v2 需要在稳定 provider 窗口重跑。

文件：`research/data/v2_deepseek_seed123.csv`、`v1_control_seed1.csv`。

### 40 条任务 validity 结构化复核（LLM-assisted）

`research/data/task_validity_reviewed.csv`（4 组 × 10 条，逐条引用 prompt/check）：

```text
valid:              31
valid_with_caveat:   3
unstable:            5
invalid:             1
```

- `invalid`：`click-m01`，prompt 与 check 的空串定义冲突；
- `valid_with_caveat`：
  - `flask-m03`：check 没验证 constant-time/XOR 要求；
  - `requests-m02`：Python check 只保留 FunctionDef，模块级 import 被丢弃；
  - `serde-m01`：bare rustc 无 feature cfg，可能把函数编译掉；
- `unstable`：5 个翻转任务；
- 其余 31 条在 40 条结构化复核中判为 valid。

规则化 triage 仍保留在 `task_validity_full.csv`（34/5/1）；
结构化复核把 3 条降为 caveat，并把 `express-m04` 的 V1 歧义单独记出。

> 复核由 4 个独立 LLM reviewer 完成，每条都引用 prompt/check 证据；
> 这不是人类专家评审，论文中必须写成 LLM-assisted。

自动化 V1 结构检查（`spec_checks.csv`）：

```text
40/40 任务的 START/END/SIGNATURE 常量都出现在 prompt 里
0 个缺失
```

这只证明“签名/标记被写进 prompt”，不证明语义完全一致；
`click-m01` 的空串含义冲突仍需人工识别。

### v2 corrected task set

`research/corrected-tasks/` + `research/corrected-checks/`：

- click-m01 prompt 改为 `''`；
- Python check 保留整个 marker block，不再只留 FunctionDef；
- flask-m03 check 要求 XOR 循环；
- serde-m01 prompt 禁止 cfg/feature gating；
- express-m04 prompt 明确 `-1` 拒绝。

`tools/research/validate_v2.py` 用 3 个合成实现验证：

```text
click-m01     PASS
flask-m03     PASS
requests-m02  PASS
```

v1 观测数据保留；v2 是下一轮模型实验的 construct-valid 版本。

### 已知任务/验证问题

- `click-m01-shell_quote`：prompt 说空串返回 `""`，check 要求 `''` —— **规格冲突**。
- 多个任务有 `answer_contains` / `answer_min_chars` 的隐藏验收条件；
  代码正确但回答格式失败，会被记为任务失败。
- 预算任务（step/token）会把“代码正确”变成 failed；
  按任务设限后才通过。
- Rust 任务可能因 `cfg`/feature 门控或测试环境（`/proc`）产生环境性失败。

## 方法

1. 固定 repo commit、任务 prompt/check 指纹、二进制 SHA。
2. 对每个 run 提取 status、taskVerify、reason、changed、tokens、calls、failed checks。
3. 定义：
   - `silent = reason=done && changed=0`
   - `answer_only = status=failed && taskVerify=0`
   - `budget = reason in {step_budget,budget}`
   - `code_fail = status=failed && taskVerify!=0`
4. 三次最终 run 计算 task-level 稳定性。
5. 人工审计 40 条任务的 prompt/check 一致性（rubric 见 `task-validity-rubric.md`）。

## 限制

- 单模型、单 provider、10 个仓库、40 个任务；
- 最终三次 run 的任务级预算/任务定义有少量变化，不是完全同一配置；
- qwen 与 DeepSeek 的差异混入模型能力，不能单独归因于 harness；
- 任务是我们设计的，存在选择偏差；
- 没有外部开发者参与人类评估；
- 10 个稳定任务的 3 次重复因 provider `fetch failed` 中止，未计入结果
  （见 `research/data/stable-repeat-attempt.md`）。

## 可复现

```bash
python3 tools/research/inventory_runs.py
python3 tools/research/analyze_runs.py
python3 tools/research/task_table.py
python3 tools/research/task_validity.py
# requires provider/key and repos under out/bench-repos:
python3 tools/research/repeat_flips.py
python3 tools/research/freeze_manifest.py
```

## 论文/报告目标

> 不是宣称“我们的模型更强”，而是证明：
> **在 agentic code benchmark 里，任务有效性和审计约束必须和模型能力一起报告。**

目标产出：

- 一篇 4–6 页 workshop paper / 技术报告；
- 一个 40 任务的 validity 标注表；
- 一套可复现的 run 分析脚本；
- 匿名化 audit bundle 示例。
