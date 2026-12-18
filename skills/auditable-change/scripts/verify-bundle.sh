#!/usr/bin/env bash
# Verify an audit bundle: checksums, manifest invariants, optional journal chain.
set -euo pipefail

usage() {
  cat <<'EOF'
usage: verify-bundle.sh --bundle DIR [--ui PATH --workspace PATH]
EOF
}
die() { printf 'verify-bundle: %s\n' "$*" >&2; exit 2; }

bundle=""
ui=""
workspace=""
while [ $# -gt 0 ]; do
  case "$1" in
    --bundle) bundle="${2:-}"; shift 2 ;;
    --ui) ui="${2:-}"; shift 2 ;;
    --workspace) workspace="${2:-}"; shift 2 ;;
    --help|-h) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done
[ -n "$bundle" ] || die "missing --bundle"
[ -d "$bundle" ] || die "bundle not found: $bundle"
bundle="$(cd "$bundle" && pwd)"
if command -v sha256sum >/dev/null 2>&1; then
  sha256_check=(sha256sum -c)
elif command -v shasum >/dev/null 2>&1; then
  sha256_check=(shasum -a 256 -c)
else
  die "sha256sum or shasum required"
fi
[ -f "$bundle/SHA256SUMS" ] || die "missing SHA256SUMS"
[ -f "$bundle/manifest.json" ] || die "missing manifest.json"

(
  cd "$bundle"
  "${sha256_check[@]}" SHA256SUMS
)

python3 - "$bundle/manifest.json" <<'PY'
import json, sys
m = json.load(open(sys.argv[1], encoding="utf-8"))
if m.get("outcome") not in ("success", "failed"):
    raise SystemExit("bad outcome: %r" % m.get("outcome"))
run = m.get("run") or {}
if m.get("outcome") == "success" and (run.get("rc") != 0 or run.get("verifyRc") != 0):
    raise SystemExit("success manifest has non-zero run/verify")
if m.get("providerCommandRecorded") is not False:
    raise SystemExit("manifest must not record provider command")
secrets = m.get("secrets")
if isinstance(secrets, dict) and secrets.get("found") and not secrets.get("allowed"):
    raise SystemExit("bundle contains credentials; rerun with --allow-secrets to accept")
print("manifest: ok (outcome=%s, run=%s, verify=%s)" % (
    m.get("outcome"), run.get("rc"), run.get("verifyRc")))
PY

if [ -n "$ui" ] || [ -n "$workspace" ]; then
  [ -x "$ui" ] || die "--ui must be executable"
  [ -d "$workspace" ] || die "--workspace not found"
  workspace="$(cd "$workspace" && pwd)"
  tmp_rel=".ui/audit/verify-bundle-$$.jsonl"
  cp "$bundle/journal.jsonl" "$workspace/$tmp_rel"
  trap 'rm -f "$workspace/$tmp_rel"' EXIT
  "$ui" verify --workspace "$workspace" --journal "$tmp_rel"
fi

echo "audit bundle verified: $bundle"
