# Quickstart

## Install

Copy `skills/auditable-change` into your agent's skill directory, or keep it in
the repository root as `skills/auditable-change`.

Requirements:

```text
ui >= 0.4.0
bash, git, sha256sum, python3
```

## 1. Make a demo workspace

```bash
mkdir -p /tmp/audit-demo && cd /tmp/audit-demo
cat > greet.js <<'JS'
function greet(name) {
  return `hi ${name}`;
}
module.exports = { greet };
JS
git init -q
git add greet.js
git -c user.email=a@b -c user.name=demo commit -qm init
cat > task.md <<'MD'
Fix greet so an empty name returns "hi there" instead of "hi ".
Only change the return expression in greet.js.
MD
```

## 2. Run the skill

From a checkout of this repository:

```bash
skills/auditable-change/scripts/audit-change.sh \
  --workspace /tmp/audit-demo \
  --task-file /tmp/audit-demo/task.md \
  --ui ./ui \
  --out /tmp/audit-bundle \
  -- --mock fixtures/scenarios/fix-bug.json
```

If you have a configured provider, omit `-- --mock ...`.

## 3. Inspect

```bash
cat /tmp/audit-bundle/report.md
cat /tmp/audit-bundle/manifest.json
cat /tmp/audit-bundle/changes.diff
```

## 4. Verify

Checksums:

```bash
skills/auditable-change/scripts/verify-bundle.sh \
  --bundle /tmp/audit-bundle \
  --ui ./ui \
  --workspace /tmp/audit-demo
```

The `--ui`/`--workspace` part also re-runs `ui verify` on the archived journal.

## 5. What to review before merging

- `outcome` is `success`;
- `changes.diff` is the change you expected;
- no unexpected files in `changed-files.txt`;
- the journal's `verify.txt` says the chain is complete;
- task-specific tests pass in the original workspace.

The bundle is evidence, not approval. A human still decides whether to merge.
