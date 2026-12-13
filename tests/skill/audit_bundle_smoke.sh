#!/usr/bin/env bash
# Smoke-test the auditable-change skill with the mock model.
#   UI_BIN=/path/to/ui bash tests/skill/audit_bundle_smoke.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
UI_BIN="${UI_BIN:-ui}"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/ui-audit-skill.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

[ -x "$UI_BIN" ] || { echo "SKIP: UI_BIN not executable: $UI_BIN"; exit 0; }

WS="$TMP/repo"
BUNDLE="$TMP/bundle"
mkdir -p "$WS"
cp "$ROOT/skills/auditable-change/examples/demo/greet.js" "$WS/"
cp "$ROOT/skills/auditable-change/examples/demo/task.md" "$WS/"
git -C "$WS" init -q
git -C "$WS" add greet.js task.md
git -C "$WS" -c user.email=a@b -c user.name=demo commit -qm init

"$ROOT/skills/auditable-change/scripts/audit-change.sh" \
  --workspace "$WS" \
  --task-file "$WS/task.md" \
  --ui "$UI_BIN" \
  --out "$BUNDLE" \
  -- --mock "$ROOT/skills/auditable-change/examples/demo/mock.json" >/dev/null

grep -q '"outcome": "success"' "$BUNDLE/manifest.json"
grep -q "name || 'there'" "$WS/greet.js"
"$ROOT/skills/auditable-change/scripts/verify-bundle.sh" \
  --bundle "$BUNDLE" --ui "$UI_BIN" --workspace "$WS" >/dev/null

echo "PASS auditable-change smoke: $BUNDLE"
