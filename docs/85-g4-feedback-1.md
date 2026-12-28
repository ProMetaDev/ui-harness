# 85 · G4 外部反馈 1：Windows 11 + SymPy

日期：2026-12-28  
participant：P1（匿名，原表允许匿名引用）  
原始记录：[bench/results/2026-12-28-g4-feedback-1.md](../bench/results/2026-12-28-g4-feedback-1.md)

## 环境与任务

```text
Windows 11 Home China (10.0.26300, x86_64)
Windows PowerShell 5.1
Windows 0.5.14 zip
Node.js v24.15.0
deepseek-chat
SymPy 1890 tracked files / 119 MB
sympy__sympy-21614: Derivative.kind
```

P1 使用独立 SymPy 副本和可丢弃创作工作区；没有改动原实验目录，也没有交接模型 API key。

## 结果

- 模型在第 38 步写出了有效补丁（`sympy/core/function.py` +4 行）；
- 但主任务在 20 万 token 预算处 `budget exceeded` 中止，没有最终答复；
- 模型没有成功运行测试；人工用预建 venv 补测，`test_kind.py` 7 passed，验收脚本 PASS；
- 创作任务 `poem.md` 成功写出；
- 审批拒绝、停止子进程、审阅接受等控制能力经 P1 实测有效；
- P1 **暂时不会继续使用**，主要原因是默认配置首次调用 EISDIR，以及长任务搜索循环/预算耗尽和多个工作台状态问题。

## 确认的问题

1. **Windows setup 适配器路径**：`std::fs::canonicalize` 把 `\\?\D:\...` 写入
   `providers.json`，Node 24 报 `EISDIR`；手工去掉前缀后可绕过。
2. **grep 退化提示**：Windows 没有外部 grep 时提示“本机没有 grep，已退化为字面匹配”，
   容易被模型理解为 grep 工具不可用。
3. **长任务搜索循环**：重复搜索消耗 20 万 token；预算耗尽时没有最终答复。
4. **工作台状态同步**：
   - 刷新后残留失败横幅/重试状态，重试找不到任务；
   - 新会话切换后 `default` 仍高亮，旧消息和失败状态残留；
   - 模型写文件后左侧文件树不自动刷新；
   - `must write` 触发的隐藏追问没有显示；
   - 审阅接受/回退后基线选择错误，出现反向 diff 或 0 文件统计；
   - 取消后显示“空闲/等待/失败”，没有清楚的“已取消”终态；
   - 新手引导按 origin 存储，随机端口下每次重新弹出。
5. **预算入口**：页面没有修改 token 预算的入口，只能重启 `serve` 或加 `--max-tokens`。

## 0.5.15 处理

- `ui setup` 和 `Registry::load` 都会移除 Windows verbatim 前缀；旧配置无需手工编辑；
- Windows 无外部 grep 时改为“内置字面搜索可用，不是正则”；
- 审阅基线忽略 `pre-review-*` / `pre-revert-*` / `pre-restore-*`，修复反向 diff 和按钮状态；
- 文件树在写工具成功后刷新；
- 切换会话/收到 session-switched 时重置失败、token、旧任务和审阅状态；
- 取消事件显示中性“已取消”，任务树标记 cancelled；
- 新手引导已读状态写入 Cookie，随机端口 origin 共享；
- `must write` 的 prompted/unmet 事件转发到 SSE 并在界面显示系统说明；
- 失败重试任务用 localStorage 持久化，刷新后不会出现“没有可重试的任务”。

未在 0.5.15 内解决：

- 20 万 token 的默认预算/页面编辑入口；
- 重复搜索策略的进一步收敛；
- 任务提示自动发现项目测试环境/venv 路径；
- API key 终端隐藏输入。

0.5.15 需要 P1（或其他 Windows 用户）重新走一遍默认 setup 和 /app 流程，才能把该记录升级为“首次有效使用完成”。
