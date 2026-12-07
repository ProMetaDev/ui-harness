#!/usr/bin/env bash
set -euo pipefail
ROOT=/mnt/x/dsh_ws/ui-release-v040
CASE=/tmp/audit-case
BUNDLE=/tmp/audit-bundle
rm -rf "$CASE" "$BUNDLE"
mkdir -p "$CASE"
cp "$ROOT/skills/auditable-change/examples/demo/greet.js" "$CASE/"
cp "$ROOT/skills/auditable-change/examples/demo/task.md" "$CASE/"
git -C "$CASE" init -q
git -C "$CASE" add greet.js task.md
git -C "$CASE" -c user.email=a@b -c user.name=demo commit -qm init
"$ROOT/skills/auditable-change/scripts/audit-change.sh" \
  --workspace "$CASE" \
  --task-file "$CASE/task.md" \
  --ui /home/fairy/ui-release040-target/release/ui \
  --out "$BUNDLE" \
  -- --mock "$ROOT/skills/auditable-change/examples/demo/mock.json"
(cd "$BUNDLE" && sha256sum -c SHA256SUMS | tail -3)
