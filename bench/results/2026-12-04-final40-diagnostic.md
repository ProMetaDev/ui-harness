# 40/40 逐项诊断 · 2026-12-04

> 在最终单次 33/40 基础上，逐项处理剩余 7 个失败：
>
> - 4 个预算任务：按任务设 `max_steps`/`max_tokens`
> - 2 个行为任务：prompt 第 10 条
> - 1 个 provider model_error：重跑
>
> 结果：**40/40 success，40/40 taskVerify，40/40 有实际写入**。
> **这不是单次 run**；发布前仍需用最新任务集完整单跑。

## 结果

```text
success:    40/40
taskVerify: 40/40
changed:    40/40
```

## 最后修复

### 任务级预算

benchmark 支持在任务 JSON 里写：

```json
"max_steps": 32,
"max_tokens": 340000
```

覆盖全局值，只作用于该任务。

补跑：

```text
ripgrep-m03   success
requests-m01  success
serde-m02     success
serde-m01     success（340k）
```

### prompt 第 10 条

> 任务检查只抽取标记区间内的代码：不要依赖区间外的模块级常量/辅助函数；
> 边界不合法时必须按任务规则拒绝，不能当普通字符串。

修掉：

```text
click-m01  _UI_RC_SHELL_SAFE_CHARS 定义在标记外
express-m04 把 "-1" 当普通字符串
```

### prompt 第 11 条

> 不要给任务要求的函数加 cfg/条件编译/feature 门控。

修掉 serde-m01 的 `#[cfg(feature = ...)]` 导致 check 编译时函数不存在。

### click-m01 任务定义

原 prompt 写空串返回 `""`，check 要 `''`；修正任务 prompt 后成功。

### click-m04

provider 协议错误，重跑成功。

## 重要边界

- 40/40 是跨多轮补跑的诊断值；
- 单次最终 run 仍是 33/40；
- click 使用修正后的 `tasks-fixed/click.json`；
- 预算任务是任务级限制，不是全局放大；
- 发布前必须用最新二进制 + 修正任务集全量单跑。

## 下一步

1. 全量单跑最新 prompt + 任务级预算；
2. 如果单次仍明显低于 40，记录波动；
3. 再决定 0.3.1 / 0.4.0。
