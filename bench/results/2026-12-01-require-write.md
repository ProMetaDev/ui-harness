# require-write 真实任务结果 · 2026-12-01

> 分支 `feat/edit-closure-r2`；`--require-write` + `think=false`。
> 结果：**5/5 都被内核判 `write_required`，仍然 0 写。**
> 这说明 require-write 能封住“安静地没改却 done”，但不能让模型开始写。

## 环境

- 二进制：`/home/fairy/ui-r2-target/release/ui`
  - sha256：`a902605f8000dd7030dd94b4ac19a2dfc301ef15731eef332cd5c04bef8cd6b2`
  - version：`ui 0.3.1 (commit unknown, built 2026-12-01)`
- provider：`ollama_provider.mjs` 的 `think=false`、`num_predict=4096`、`num_ctx=16384`
- benchmark：`feat/bench-require-write` 的 `bench_repos.py`
- taskVerify：严格 START/END marker 检查

## 任务结果

| 任务 | run rc | reason | tokens | toolCalls | changed | taskVerify |
|---|---:|---|---:|---:|---:|---:|
| flask-m03-constant_time_equal | 1 | write_required | 15,461 | 3 | 0 | 1 |
| flask-m02-quote_header_value | 1 | write_required | 20,068 | 4 | 0 | 1 |
| axios-m01-JoinUrlPath | 1 | write_required | 128,593 | 16 | 0 | 1 |
| axios-m02-ParseRetryAfter | 1 | write_required | 155,723 | 18 | 0 | 1 |
| axios-m04-ScalarEqual | 1 | write_required | 132,460 | 17 | 0 | 1 |

共同点：

- 模型只调 `fs_read`，没有调用 `fs_write`/`fs_edit`/`fs_append`；
- 模型最终输出“已实现”文字，但 `changed=0`；
- require-write 注入过一次提示，模型仍未写；
- 内核以 `reason=write_required`、退出码 1 拒绝收工。

## 与之前对比

- 不启用 require-write 时：`run rc=0 / reason=done / changed=0`，任务“安静地失败”；
- 启用 require-write 后：同一行为变成 `run rc=1 / reason=write_required`，失败显形；
- 但模型行为没有改变：仍然只读不写。

因此：

> **require-write 修的是“失败被记成成功”，不是“模型不会写”。**

## 证据

- 每个任务的 `report.json`、`run-manifest.json`、`archive/` 在 `out/bench/ab/4096-ctx16k-nothink/`；
- 归档 journal 可见只有 `fs_read` 工具调用；
- `taskVerify` stderr：`expected exactly one START/END marker pair`。

## 下一步

1. 不要继续加 recovery 文案；
2. 查为什么模型只读不写：
   - `fs_append` 是否在真实提示词/工具清单里；
   - tool_choice 是否可强制为 required；
   - 读输出被截断（axios 17 次 fs_read 同一文件）是否让模型丢失编辑上下文；
3. 用同一批 5 任务验证“强制工具调用/更强写提示”；
4. 再决定 0.3.1 / 0.4.0。
