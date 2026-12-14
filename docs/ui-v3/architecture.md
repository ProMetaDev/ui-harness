# UI V5 · 产品与前端架构

> 状态：设计阶段。V4 是静态视觉原型；本文定义生产实现。
> 目标：专业、易懂、覆盖全部已有能力、可扩展、可审计。

## 0. 决策摘要

1. **一个产品，不做“简单模式/专业模式”两套割裂 UI**。默认是任务工作台；审计是一级能力，但通过分层展示。
2. **旧 `chat.html` 冻结，保留为 `/advanced`**。新 UI 是独立的 `/app`，不再往 198KB 页面注入 CSS。
3. **三栏固定工作台**：
   - 左：工作区 / 工具 / 文件 / 任务；
   - 中：参数 + 对话 + 输入；
   - 右：执行指标 + 审计 + 任务流程。
4. **状态先行**：服务端提供规范化的 `RunView`，前端不解析原始 journal 来拼主界面。
5. **注册表 + 事件适配器**：面板、流程节点、工具、审计导出器都通过注册表扩展；未知事件/节点优雅降级。
6. **技术上先不引入前端框架**：ES modules + 轻量 store + 注册表。保持“单二进制、无 Node 运行时、无第三方运行时依赖”。如果未来组件数量超过约 40 个，再替换渲染层，状态/API 契约不变。

## 1. 为什么不是继续改现有页面

现有 `ui serve` 是“操作员控制台”：

```text
对话 / 工作区 / 能力 / 实验室
右侧 token / queue / step / snapshot
底部状态栏
```

这不是错，但它的组织单位是**功能**，不是**任务**。

新 UI 的组织单位是：

```text
项目 → 任务 → 执行 → 审阅 → 记录
```

所以不能再靠隐藏面板得到“用户版”。要另建一个产品壳，复用同一个内核和 API。

## 2. 信息架构

### 2.1 路由

```text
/app                       默认工作台
/app/tasks/:taskId         某个任务
/app/record/:runId         执行记录 / 审计
/app/settings              设置、模型、参数
/advanced                  旧控制台（保留，供调试与深度能力）
```

第一阶段 `/app` 可以只服务单个 workspace，但路由必须先按“多任务、多 run”设计，避免后面重写。

### 2.2 三栏职责

```text
┌────────────────────────────────────────────────────────────────────┐
│ 项目 axios / main · 任务「补全 README 安装步骤」      [审阅修改]   │
├─────────────┬──────────────────────────────────────┬───────────────┤
│ 左：工作区   │ 中：参数 + 对话                       │ 右：执行摘要   │
│             │                                      │               │
│ 项目         │ 模型/权限/步数/自动验证               │ 指标           │
│ 工具开关     │                                      │ 审计状态       │
│ 文件树       │ 用户 / Agent / 工具摘要               │ 任务流程图     │
│ 任务列表     │                                      │               │
│             │ 输入框                                │ 记录入口       │
└─────────────┴──────────────────────────────────────┴───────────────┘
```

### 2.3 左栏

- **工作区**：仓库、分支、本地路径、切换项目；
- **工具**：启用/禁用，显示风险与权限；
- **文件**：树、变更标记、点击预览；
- **任务**：当前/历史任务、排队状态；
- **能力/技能**：作为工具抽屉的子页，不再一级工作台。

### 2.4 中栏

- 顶部：**任务参数**，只影响下一次运行：
  - 模型；
  - 权限模式（只读/标准/严格）；
  - 最大步数/预算；
  - 自动验证；
  - 高级参数折叠。
- 主体：**对话**，但工具调用显示为可折叠摘要，不堆原始日志。
- 底部：输入框；运行中显示停止；等待审阅时显示主按钮。

### 2.5 右栏

- 上：**执行指标**（文件、行变更、步骤、事件、耗时）；
- 中：**审计状态**（链完整、checkpoint、可导出、可回放）；
- 下：**任务流程图**（理解 → 计划 → 编辑 → 验证 → 审阅 → 记录）；
- 每个节点可点击，跳到对应的执行记录或 diff。

## 3. 全功能映射

所有已有能力都必须保留，但分到不同层级，不做删除。

| 已有能力 | 新位置 | 层级 |
|---|---|---|
| `ui run` / chat / SSE 流 | 中栏对话 | 一级 |
| 模型、权限、步数、预算 | 中栏参数栏 | 一级 |
| 工具列表与启停 | 左栏“工具” | 一级 |
| 工作区文件树、文件预览 | 左栏“文件” | 一级 |
| 任务/session | 左栏“任务” | 一级 |
| diff / hunk review / accept / revert | 审阅弹层 + 右栏修改摘要 | 一级/二级 |
| checkpoint | 审阅弹层下拉 + 记录页 | 二级 |
| journal / hash chain / verify | 右栏审计卡 + 记录页 | 二级 |
| 任务执行流程 | 右栏流程图 | 一级 |
| 能力/技能 | 左栏工具抽屉 / 设置 | 二级 |
| replay | 记录页 | 二级 |
| export HTML / audit bundle | 记录页 | 二级 |
| 实验室 / benchmark | 记录页的“实验”或 `/advanced` | 三级 |
| 管理员 / RBAC | `/advanced` / 设置 | 三级 |
| 主题/皮肤 | 设置；默认只保留专业主题 | 三级 |
| 看板娘/引导 | 不再使用；改为任务内引导 | 移除 |

## 4. 数据与状态模型

### 4.1 服务端：RunView

**journal 是事实来源；RunView 是展示投影。**

```text
Journal (hash chained)
        │
        ▼
RunView projection
        │
        ├── HTTP: /api/run
        ├── SSE:  /api/events
        └── TUI / export / tests
```

`RunView` 至少要能回答：

```json
{
  "id": "run-...",
  "task": "补全 README 安装步骤",
  "status": "running",
  "phase": "edit",
  "model": "deepseek",
  "params": {"permission": "standard", "maxSteps": 20},
  "steps": [
    {"id": "understand", "label": "理解仓库", "status": "done"},
    {"id": "plan", "label": "计划", "status": "done"},
    {"id": "edit", "label": "编辑", "status": "active", "detail": "README.md"},
    {"id": "verify", "label": "验证", "status": "pending"},
    {"id": "review", "label": "审阅", "status": "pending"}
  ],
  "changes": {
    "checkpoint": "cp-...",
    "files": [
      {"path": "README.md", "add": 18, "del": 2, "status": "pending"}
    ]
  },
  "audit": {
    "events": 42,
    "chainOk": true,
    "replayable": true,
    "exportable": true
  }
}
```

本轮无法立刻实现 `RunView` 全量投影时，前端可以先从现有 SSE 事件派生，但**契约要先固定**，后续把派生逻辑移到 Rust。

### 4.2 前端：Store

```text
SSE / fetch
   │
   ▼
EventAdapter ──► Store.dispatch(action)
                      │
                      ▼
                 derived selectors
                      │
        ┌─────────────┼─────────────┐
        ▼             ▼             ▼
     LeftPanel     Transcript    RightPanel
```

约束：

- 组件**不直接**写 DOM 状态机，不直接监听 SSE；
- 未知事件不崩溃，进入 `unknown` 列表，显示在审计详情；
- 断线重连按 `since` / `epoch` 处理；
- 运行状态只从 store 派生，避免多个 DOM 标记互相矛盾。

## 5. 前端结构

```text
ui-cli/assets/web/
  app.html
  styles/
    tokens.css
    base.css
    layout.css
    components.css
  js/
    app.js              入口
    api.js              fetch/SSE
    store.js            store + selectors
    events.js           SSE -> actions
    registry.js         slot/component 注册
    components/
      WorkspacePanel.js
      ToolsPanel.js
      FileTree.js
      TaskList.js
      ParamBar.js
      Transcript.js
      Composer.js
      RunMetrics.js
      AuditCard.js
      FlowGraph.js
      ReviewModal.js
      RecordPage.js
```

### 5.1 不引入框架

原因：

- runtime 只有一个 Rust 二进制，不能依赖 Node/npm；
- 当前前端是单 HTML，继续堆叠会继续恶化；
- ES modules + 小 store 足以支撑这个规模；
- 商店/构建链会破坏“零依赖”的可审计属性。

约束：

- 每个组件是纯函数：`render({state, actions}) -> HTMLElement`；
- 需要更新时由 store 订阅触发局部重渲染；
- 不引入虚拟 DOM；重渲染粒度按组件；
- 类型用 JSDoc 或后续 TypeScript 编译，但 runtime 保持无依赖。

### 5.2 注册表

```js
registerPanel({
  id: "tools",
  slot: "left",
  order: 20,
  render: ({state, actions}) => ...
});

registerToolRenderer("shell", {
  icon: "terminal",
  risk: "requires-approval",
  render: ...
});

registerFlowNode("verify", {
  label: "验证",
  icon: "shield",
  onOpen: (run) => go(`/app/record/${run.id}#verify`)
});
```

扩展新功能 = 注册组件/节点/导出器，不改 Shell。

### 5.3 UI Manifest

服务端返回：

```text
GET /api/ui/manifest
```

```json
{
  "version": 1,
  "features": {"review": true, "audit": true, "lab": false},
  "tools": [{"name": "shell", "risk": "exec"}],
  "slots": ["left", "center", "right"],
  "flowNodes": ["understand", "plan", "edit", "verify", "review"],
  "exporters": ["html", "bundle"]
}
```

前端只注册已知组件；manifest 提供排序、可见性、feature flag。未知 id 使用默认渲染，不使页面空白。

## 6. 扩展点清单

| 扩展点 | 改动位置 | 不改什么 |
|---|---|---|
| 新工具 | Rust `registry()` + manifest | 左栏布局 |
| 新流程节点 | `flowNodes` 注册 | Shell |
| 新右侧卡片 | `slot: right` 注册 | 中栏 |
| 新审计导出器 | `exporters` 注册 | 审计页布局 |
| 新设置项 | `ParamBar` 注册表 | 对话 |
| 新任务来源 | task adapter | 任务列表 |
| 新模型 | provider 配置 | UI |

## 7. 视觉系统

- 中性背景、白色面板、单一绿色强调色；
- 状态色只表示状态：running / waiting / done / failed；
- 12–14px 常规文本，11–12px 元信息；
- 8px 间距网格；
- 阴影仅用于浮层；
- 图标只使用：文件、终端、检查、盾牌、警告；
- 去掉看板娘、皮肤、感叹号、装饰性动画；
- 动效只用于“任务正在运行”和“步骤推进”。

## 8. 测试与验收

- **Reducer 单测**：每种 SSE 事件 → store 状态；
- **事件 fixture**：从真实 journal 回放，验证 UI 不崩；
- **契约测试**：`RunView` / `/api/state` / `/api/events`；
- **浏览器 e2e**：发送、审批、审阅、接受、撤销、导出；
- **可视回归**：任务运行/等待审阅/完成/失败四种状态；
- **可访问性**：审批卡焦点、键盘、aria-label；
- **功能 parity**：旧页面功能逐项打勾，未迁移前不删旧页面。

## 9. 迁移路线

### Phase 0：壳

- `/app` 路由；
- 三栏布局；
- design tokens；
- 旧 `/` 保持 `/advanced`。

### Phase 1：可用的单任务

- 参数栏；
- 对话/SSE；
- 工具调用摘要；
- 停止；
- 用量/步骤显示。

### Phase 2：工作区与审阅

- 文件树/预览；
- diff / 接受 / 撤销；
- checkpoint；
- 变更摘要。

### Phase 3：审计与流程

- RunView；
- 流程图节点；
- 记录页；
- 验证/导出；
- 回放。

### Phase 4：多任务与高级能力

- 任务历史、session；
- 能力/技能；
- 实验/benchmark；
- 管理/RBAC；
- 旧页面降级为 `/advanced`。

## 10. 风险

1. **双 UI 维护**：旧页面必须冻结，不再加功能；新页面按清单迁移。
2. **API 语义不够**：需要 RunView 投影，否则前端会复制 journal 解析逻辑。
3. **前端无框架**：组件接口和 store 纪律必须严格，否则会退回意大利面。
4. **流式/审批重连**：必须用事件序号和幂等动作，不靠 DOM 状态猜。
5. **权限/RBAC**：按钮可用性必须来自 perms，而不是默认显示。
6. **移动端**：三栏必须在窄屏折叠成单栏；右栏改成抽屉。

## 11. 下一步

1. 固化 `RunView` 和 `/api/ui/manifest` 契约；
2. 建 `/app` 壳和 store；
3. 只接通“发送 → 流式 → 停止”；
4. 再接通审阅/审计；
5. 旧页保留为 `/advanced`，直到 parity checklist 全绿。
