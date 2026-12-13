#!/usr/bin/env bash
set -euo pipefail
ROOT=/mnt/x/dsh_ws/ui-release-v040
CASE=/home/fairy/audit-real
REPO=$CASE/repo
BUNDLE=$CASE/bundle
UI=/home/fairy/ui-release041-target/release/ui

rm -rf "$CASE"
mkdir -p "$REPO"
cp -a /mnt/x/dsh_ws/harness-v2/out/bench-repos/axios/. "$REPO/"
rm -rf "$REPO/.ui"
mkdir -p "$CASE"

python3 - "$CASE/task.md" <<'PY'
import json, sys
src = "/mnt/x/dsh_ws/harness-v2/out/bench/rc-0.3.1-edit-recovery-r2-modify/tasks.json"
tasks = json.load(open(src, encoding="utf-8"))
t = next(x for x in tasks if x["id"] == "axios-m01-JoinUrlPath")
open(sys.argv[1], "w", encoding="utf-8").write(t["prompt"])
PY

cd "$REPO"
git add -A >/dev/null 2>&1 || true
git -c user.email=a@b -c user.name=audit commit -qm "audit baseline" || true

UI_BIN="$UI" \
UI_MODEL_CMD=/home/fairy/ui-v2/deepseek_provider.sh \
"$ROOT/skills/auditable-change/scripts/audit-change.sh" \
  --workspace "$REPO" \
  --task-file "$CASE/task.md" \
  --ui "$UI" \
  --out "$BUNDLE" \
  --model-label "DeepSeek (real audit bundle)"
