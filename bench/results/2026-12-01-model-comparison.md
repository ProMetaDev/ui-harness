# 模型对照：同一批 modify 任务 · 2026-12-01

> 同一批 5 个任务、同一个 `--require-write` 二进制、同一套严格 taskVerify。
> 只换模型/provider。结论很直接：**模型能力是当前主要变量。**

## 环境

- UI：`/home/fairy/ui-r2-target/release/ui`
  - sha256：`a902605f8000dd7030dd94b4ac19a2dfc301ef15731eef332cd5c04bef8cd6b2`
- benchmark：`feat/edit-closure-r2` 的 `bench_repos.py`
- 严格 taskVerify：START/END marker 必须恰好一对
- 任务：flask-m03、flask-m02、axios-m01、axios-m02、axios-m04

## 结果

### qwen3-win-fast:latest

| 任务 | status | rc | reason | tokens | calls | changed | taskVerify |
|---|---:|---:|---|---:|---:|---:|---:|
| flask-m03 | failed | 1 | write_required | 13,104 | 2 | 0 | 1 |
| flask-m02 | failed | 0 | done | 8,543 | 2 | 1 | 1 |
| axios-m01 | failed | 1 | write_required | 17,109 | 3 | 0 | 1 |
| axios-m02 | failed | 1 | write_required | 51,451 | 8 | 0 | 1 |
| axios-m04 | failed | 0 | done | 8,147 | 2 | 1 | 1 |

**0/5 success。** 2 个任务确实写了，但内容不满足 taskVerify；3 个根本没写。

### DeepSeek（deepseek-flash，JSON 协议）

| 任务 | status | rc | reason | tokens | calls | changed | taskVerify |
|---|---:|---:|---|---:|---:|---:|---:|
| flask-m03 | **success** | 0 | done | 35,069 | 10 | 1 | 0 |
| flask-m02 | **success** | 0 | done | 60,261 | 11 | 1 | 0 |
| axios-m01 | **success** | 0 | done | 61,350 | 14 | 1 | 0 |
| axios-m02 | **success** | 0 | done | 50,479 | 10 | 1 | 0 |
| axios-m04 | **success** | 0 | done | 51,510 | 16 | 1 | 0 |

**5/5 success，全部 changed=1、taskVerify=0。**

合计：

```text
258,669 tokens
61 tool calls
5/5 success
```

## 关键差异

1. DeepSeek 会实际调用 `fs_append`，并读取/核对结果；
2. qwen3-win-fast 经常只 `fs_read` 两次就宣称完成；
3. qwen3 14b 还会把 thinking 用满，产生空 content；
4. `fs_append` 在核心 registry 中存在，但最初 benchmark 的 Ollama provider tool schema 里没有它——这是 adapter 配置 bug，不是内核 bug；
5. 即使补上 `fs_append`，qwen3 仍不能稳定写入。

## 不能忽略的边界

- 这是 5 个任务、单次运行，不是 40/120 任务的最终结论；
- DeepSeek 使用 JSON 协议，token 成本明显更高；
- qwen3 的失败可能包含任务设计/模型版本因素；
- 原始 120 任务基线用的是 qwen3，不能把这次 5/5 直接当作“0.3.1 已修复”。

## 结论

> **继续在 qwen3 上堆恢复提示/预算的收益已经很低；更强模型在同一任务集上 5/5 成功。**
>
> 下一步应该：固定 DeepSeek 作为 RC 复测模型，跑完整 40 个 modify；qwen3 结果保留为对照，不作为唯一发布门槛。

## 下一步

1. 用 DeepSeek 跑完整 40 个 modify；
2. 用同一严格 taskVerify 重判 0.3.0 基线；
3. 记录模型/commit/task fingerprint；
4. 再决定 0.3.1 / 0.4.0；
5. 把 Ollama provider 的 `fs_append` schema 修复记录到通用 adapter 文档。
