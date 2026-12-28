# 83 · G4/G6 外部验证协议

> 状态：进行中。已回收 1 份外部试用记录（participant P1，Windows 11 / PowerShell 5.1 / Node 24 / SymPy）；G4 仍为 0/3 有效完成记录，G6 仍待独立复核。G4 和 G6 都不能由项目作者自证，必须由项目之外的人完成。

## G4：至少 3 位外部用户

### 目标

验证一个不熟悉项目的开发者，能否在干净环境里完成：

```text
安装 → ui setup → ui serve → 打开 /app → 修改一个真实小任务
→ 运行验证 → 导出审计包
```

同时记录失败发生在哪一步，而不是只问“好不好用”。

### 参与门槛

- 3 位以上非项目作者；
- 每人至少在自己的一个真实项目里使用；
- 能说明使用场景与持续时间；
- 不需要 star、转发或公开背书。

### 环境矩阵

至少覆盖：

```text
Linux 干净环境
Windows 干净环境
macOS 干净环境
```

当前优先补 Windows 默认 token 走查和 macOS 首次安装；Linux 继续作为回归基线。

### 记录格式

每个用户只记录最小必要信息：

```text
participant_id（不做真实姓名公开）
platform, shell, install_source
project_size/language
task_type
first_success_minutes
使用时长
卡点步骤
是否继续使用
失败日志是否可脱敏分享
```

禁止收集：

- API key、cookie、token；
- 私密仓库完整内容；
- 与验证无关的个人信息。

### 验收

G4 关闭需要：

- 3 位外部用户的实际记录；
- 至少 1 位在没有作者实时协助的情况下完成首次有效使用；
- 报告中明确列出未解决卡点；
- 不能以作者自己的测试账号、同事代填、star 数代替外部用户证据。

### 已回收记录

| participant | 环境 | 任务 | 结果 | 是否继续 | 主要卡点 |
|---|---|---|---|---|---|
| P1 | Windows 11 / PowerShell 5.1 / Node 24.15 | SymPy `sympy__sympy-21614` + 创作任务 | 补丁被人工验证有效，但主任务因预算中止、无最终答复 | 暂时不会 | setup 的 `\\?\` 适配器路径导致 EISDIR；重复搜索耗尽 20 万 token；工作台状态同步/审阅显示/取消终态多问题 |

原始记录：[bench/results/2026-12-28-g4-feedback-1.md](../bench/results/2026-12-28-g4-feedback-1.md)（允许匿名引用）。

P1 的反馈说明“首轮默认配置开箱”还没有通过，暂不计为 G4 的“首次有效使用完成”样本。0.5.15 已针对其中的 Windows setup、grep 提示和工作台状态问题做修复，需要重新实测。

## G6：修复后的独立安全复核

### 复核范围

- `/api/project/open`：token 传递、项目根范围、受信代理禁用、子进程上限与回收；
- provider 启动：argv/env 隔离、Windows 参数、setup 默认路径；
- OIDC：upstream 与 userinfo 的 HTTPS 约束、转发头与身份；
- `/api/revert`、`/api/session/archive`、审计事件与脱敏缓存；
- `auditable-change`：secrets 扫描、macOS 兼容、bundle 校验；
- 继续复核三轮评审尚未关闭的 P0/P1。

### 复核输出

复核者需要给出：

```text
复核 commit
复核范围
发现列表（P0/P1/P2 或 none）
未决项与接受的残余风险
结论是否为“无未决 P0/P1”
```

### 验收

- 复核发生在第三轮修复之后的提交上，而不是修复前的 `v0.5.10`；
- 结论写入 `docs/33` 或独立复核记录；
- 若有 P0/P1 未决，G6 不能关闭，也不能用“计划修复”替代。

## 执行顺序

1. 先完成 G4 的干净环境走查，整理失败项；
2. 修复影响首次使用的 P0/P1；
3. 在待发布 commit 上请独立安全复核者复核；
4. 两项通过后，才有条件讨论 30 天契约冻结和 1.0 准入。

当前这两项均未开始，代码修复和 CI 通过不等于 G4/G6 已满足。
