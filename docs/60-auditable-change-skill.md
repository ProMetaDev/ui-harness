# 60 · Auditable Change Skill

> 把一个代码修改任务包装成 Agent Skill：调用方只看到“改代码”，
> 审计方拿到可离线校验的 evidence bundle。

## 1. 为什么不是再做一个 coding agent

普通 coding agent 的产物是：

```text
一段对话 + 一个 diff
```

这在事后无法回答：

- 当时到底跑的是哪个任务？
- 哪个二进制、哪个 commit、哪个模型？
- 模型读了什么、写了什么？
- 证据有没有被篡改？

`auditable-change` 的产物是：

```text
task + hash-chained journal + diff + manifest + checksums
```

它不承诺代码正确；它承诺**改动过程可追溯、证据可校验**。

## 2. 包结构

```text
skills/auditable-change/
├── SKILL.md
├── README.md
├── scripts/
│   ├── audit-change.sh
│   └── verify-bundle.sh
├── references/
│   ├── evidence-protocol.md
│   └── quickstart.md
└── examples/demo/
```

`SKILL.md` 是入口；脚本只依赖 `ui`、`bash`、`git`、`sha256sum`、`python3`。

## 3. 调用

```bash
skills/auditable-change/scripts/audit-change.sh \
  --workspace /path/to/repo \
  --task-file task.md \
  --ui /path/to/ui \
  --out /tmp/audit-bundle
```

默认传 `--require-write`：任务没有成功写入就判失败。

## 4. Bundle

```text
manifest.json       # skill/ui/sha/commit/task hash/outcome
task.md
journal.jsonl       # ui 哈希链
changes.diff        # git diff
changed-files.txt   # git status（含未跟踪文件）
verify.txt          # ui verify
replay.txt          # ui replay
run.stdout/stdout
answer.txt
report.md
SHA256SUMS
```

验证：

```bash
sha256sum -c SHA256SUMS
ui verify --workspace /repo --journal .ui/audit/...jsonl
```

## 5. 边界

- 不自动 merge/push/tag/deploy；
- 不读取 `secrets/`；
- 不把 provider 命令行/API key 写进 manifest；
- `outcome=success` 只表示 run+verify 通过，不表示语义正确；
- 打印/发布 bundle 前要脱敏路径和仓库名。

## 6. 上架策略

1. 独立仓库 `ui-harness-skills`，先只放这一个 skill；
2. 依赖 `ui >= 0.4.0, < 0.5.0`；
3. 附 demo、quickstart、离线验证命令；
4. 发布 skill `v0.1.0` + `SHA256SUMS`；
5. 用真实改代码 benchmark（10 repos / 40 tasks）做公开证据；
6. 找 3 个设计伙伴试用，收集“审计包是否够用”的反馈。

## 7. 一句话

> **Skill 是分发层，Harness 是审计运行时。**
>
> 让 Skill 依赖 Harness，把 evidence bundle 当产品。
