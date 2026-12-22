#!/usr/bin/env bash
# Run one controlled change and write an auditable bundle.
# Usage:
#   audit-change.sh --workspace PATH --task-file PATH [--ui PATH] [--out DIR]
#                   [--journal REL] [--allow-no-write] [-- <extra ui run args>]
set -euo pipefail

usage() {
  cat <<'EOF'
usage: audit-change.sh --workspace PATH --task-file PATH [options]

required:
  --workspace PATH      repository/workspace to modify
  --task-file PATH      task text

options:
  --ui PATH             ui binary (default: UI_BIN or ui on PATH)
  --out DIR             bundle output (default: ./audit-bundle)
  --journal REL         journal path relative to workspace
                        (default: .ui/audit/audit-<timestamp>.jsonl)
  --model-label LABEL   label recorded in manifest (no command/secret)
  --allow-no-write      do not pass --require-write
  --allow-secrets       write a bundle even when `ui secrets` finds credentials
  --                    remaining args passed to `ui run`

exit:
  0 run+verify passed and no secrets found
  1 run/verify failed or secrets found (bundle still written)
  2 usage/preflight error
EOF
}

die() { printf 'audit-change: %s\n' "$*" >&2; exit 2; }

# macOS 没有 sha256sum；优先 GNU coreutils，其次 shasum。
if command -v sha256sum >/dev/null 2>&1; then
  sha256_cmd=(sha256sum)
elif command -v shasum >/dev/null 2>&1; then
  sha256_cmd=(shasum -a 256)
else
  die "sha256sum or shasum required"
fi
sha256_file() { "${sha256_cmd[@]}" "$1" | awk '{print $1}'; }

workspace=""
task_file=""
ui="${UI_BIN:-ui}"
out="./audit-bundle"
journal_rel=""
model_label="${UI_MODEL_LABEL:-unspecified}"
allow_no_write=0
allow_secrets=0
extra=()

while [ $# -gt 0 ]; do
  case "$1" in
    --workspace) workspace="${2:-}"; shift 2 ;;
    --task-file) task_file="${2:-}"; shift 2 ;;
    --ui) ui="${2:-}"; shift 2 ;;
    --out) out="${2:-}"; shift 2 ;;
    --journal) journal_rel="${2:-}"; shift 2 ;;
    --model-label) model_label="${2:-}"; shift 2 ;;
    --allow-no-write) allow_no_write=1; shift ;;
    --allow-secrets) allow_secrets=1; shift ;;
    --help|-h) usage; exit 0 ;;
    --) shift; extra=("$@"); break ;;
    *) die "unknown argument: $1" ;;
  esac
done

[ -n "$workspace" ] || die "missing --workspace"
[ -n "$task_file" ] || die "missing --task-file"
[ -d "$workspace" ] || die "workspace not found: $workspace"
[ -f "$task_file" ] || die "task file not found: $task_file"
[ -x "$ui" ] || die "ui not executable: $ui (pass --ui)"
command -v git >/dev/null 2>&1 || die "git required"
command -v python3 >/dev/null 2>&1 || die "python3 required for manifest"

workspace="$(cd "$workspace" && pwd)"
task_file="$(cd "$(dirname "$task_file")" && pwd)/$(basename "$task_file")"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

if [ -z "$journal_rel" ]; then
  stamp="$(date -u +%Y%m%dT%H%M%SZ)"
  journal_rel=".ui/audit/audit-${stamp}.jsonl"
fi
case "$journal_rel" in
  /*|*..*) die "--journal must be a workspace-relative path without .." ;;
esac

mkdir -p "$workspace/.ui/audit"
answer_rel=".ui/audit/answer-$(basename "$journal_rel" .jsonl).txt"
answer_abs="$workspace/$answer_rel"
journal_abs="$workspace/$journal_rel"

# A pre-existing journal must not be silently appended to.
[ ! -e "$journal_abs" ] || die "journal already exists: $journal_rel"
[ ! -e "$answer_abs" ] || die "answer already exists: $answer_rel"

# Snapshot git state before running.
repo_commit=""
repo_dirty_before="no-git"
if git -C "$workspace" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  repo_commit="$(git -C "$workspace" rev-parse HEAD 2>/dev/null || true)"
  if [ -n "$(git -C "$workspace" status --porcelain 2>/dev/null || true)" ]; then
    repo_dirty_before="yes"
  else
    repo_dirty_before="no"
  fi
fi

ui_version="$("$ui" --version 2>/dev/null | head -1 || true)"
ui_sha="$(sha256_file "$ui")"
task_sha="$(sha256_file "$task_file")"
created_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"

# Capture run output; do not abort before the bundle is written.
set +e
require_flag=()
if [ "$allow_no_write" -eq 0 ]; then
  require_flag=(--require-write)
fi
"$ui" run --workspace "$workspace" --task-file "$task_file" --yes \
  --journal "$journal_rel" --result-file "$answer_abs" \
  "${require_flag[@]}" "${extra[@]}" >"$out/run.stdout" 2>"$out/run.stderr"
run_rc=$?
set -e

# Verify the journal chain. The journal may be absent for a very early failure.
verify_rc=1
if [ -f "$journal_abs" ]; then
  set +e
  "$ui" verify --workspace "$workspace" --journal "$journal_rel" \
    >"$out/verify.txt" 2>&1
  verify_rc=$?
  set -e
else
  printf 'no journal produced\n' >"$out/verify.txt"
fi

# Replay is best effort; its failure does not invalidate the chain check.
if [ -f "$journal_abs" ]; then
  set +e
  "$ui" replay --workspace "$workspace" --journal "$journal_rel" \
    >"$out/replay.txt" 2>&1
  set -e
else
  printf 'no journal produced\n' >"$out/replay.txt"
fi

cp "$task_file" "$out/task.md"
if [ -f "$journal_abs" ]; then
  cp "$journal_abs" "$out/journal.jsonl"
else
  : >"$out/journal.jsonl"
fi
if [ -f "$answer_abs" ]; then
  cp "$answer_abs" "$out/answer.txt"
else
  : >"$out/answer.txt"
fi

if git -C "$workspace" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  git -C "$workspace" diff --binary >"$out/changes.diff" 2>/dev/null || true
  git -C "$workspace" status --porcelain >"$out/changed-files.txt" 2>/dev/null || true
else
  : >"$out/changes.diff"
  : >"$out/changed-files.txt"
fi

# 审计包会被转发：扫描完整输出目录，覆盖 changes.diff、answer、stdout/stderr、
# task 等 CLI 直接把原文落盘的载荷；命中且未显式放行时，只保留排障文件。
secrets_rc=0
set +e
"$ui" secrets --workspace "$workspace" --journal "$journal_rel" --scan-dir "$out" --json \
  >"$out/secrets.txt" 2>&1
secrets_rc=$?
set -e
if [ "$secrets_rc" -ne 0 ] && [ "$allow_secrets" -eq 0 ]; then
  rm -f -- "$out/task.md" "$out/journal.jsonl" "$out/answer.txt" \
    "$out/changes.diff" "$out/changed-files.txt" "$out/verify.txt" \
    "$out/replay.txt" "$out/run.stdout" "$out/run.stderr"
fi

outcome="failed"
if [ "$run_rc" -eq 0 ] && [ "$verify_rc" -eq 0 ]; then
  outcome="success"
fi

python3 - "$out" "$workspace" "$task_sha" "$ui_version" "$ui_sha" \
  "$repo_commit" "$repo_dirty_before" "$run_rc" "$verify_rc" "$outcome" \
  "$model_label" "$created_at" "$journal_rel" "$secrets_rc" "$allow_secrets" <<'PY'
import json, os, sys
out, workspace, task_sha, ui_version, ui_sha, commit, dirty, run_rc, verify_rc, outcome, model, created, journal, secrets_rc, allow_secrets = sys.argv[1:]
def files():
    names = []
    for name in sorted(os.listdir(out)):
        p = os.path.join(out, name)
        if os.path.isfile(p) and name not in ("manifest.json", "SHA256SUMS"):
            names.append(name)
    return names
manifest = {
    "schema": 1,
    "skill": "auditable-change@0.1.0",
    "ui": {"version": ui_version, "sha256": ui_sha},
    "repo": {"path": workspace, "commit": commit, "dirtyBefore": dirty},
    "task": {"sha256": task_sha, "file": "task.md"},
    "run": {"rc": int(run_rc), "verifyRc": int(verify_rc)},
    "secrets": {
        "rc": int(secrets_rc),
        "found": int(secrets_rc) != 0,
        "allowed": int(allow_secrets) == 1,
    },
    "outcome": outcome,
    "modelLabel": model,
    "createdAt": created,
    "journal": journal,
    "changedFiles": [],
    "providerCommandRecorded": False,
    "notes": [
        "changes.diff is git diff, so it does not include untracked files",
        "verify.txt is the chain check; outcome does not imply semantic correctness",
    ],
}
try:
    with open(os.path.join(out, "changed-files.txt"), encoding="utf-8") as f:
        manifest["changedFiles"] = [line.rstrip("\n") for line in f if line.strip()]
except OSError:
    pass
with open(os.path.join(out, "manifest.json"), "w", encoding="utf-8") as f:
    json.dump(manifest, f, ensure_ascii=False, indent=2)
    f.write("\n")
PY

secrets_note=""
[ "$allow_secrets" -eq 1 ] && secrets_note=" (allowed by --allow-secrets)"

cat >"$out/report.md" <<EOF
# Audit bundle

- outcome: **${outcome}**
- run rc: ${run_rc}
- verify rc: ${verify_rc}
- secrets scan rc: ${secrets_rc}${secrets_note}
- repo commit: ${repo_commit:-not-a-git-repo}
- repo dirty before: ${repo_dirty_before}
- ui: ${ui_version}
- model label: ${model_label}
- task sha256: ${task_sha}
- created: ${created_at}

## Files

- \`manifest.json\` — hashes, commit, version, outcome
- \`task.md\` — exact task text
- \`journal.jsonl\` — hash-chained tool journal
- \`changes.diff\` — git diff (untracked files are not included)
- \`changed-files.txt\` — git status
- \`verify.txt\` — ui verify output
- \`replay.txt\` — ui replay output
- \`run.stdout\` / \`run.stderr\` — raw CLI output (may contain workspace data)
- \`answer.txt\` — final model answer
- \`secrets.txt\` — \`ui secrets\` scan result (rc=1 means credentials found)
- \`SHA256SUMS\` — checksums

If \`secrets_rc\` is nonzero and \`--allow-secrets\` was not passed, the raw payload
files were removed and only manifest/report/secrets remain.

## What this proves

The bundle proves that this task was run in this workspace, against this UI
binary, and that the journal chain verifies. It does **not** prove the change
is semantically correct; review \`changes.diff\` and the task's own tests.

## Verify offline

\`\`\`bash
sha256sum -c SHA256SUMS
# macOS: shasum -a 256 -c SHA256SUMS
\`\`\`

If you have the original workspace and UI:

\`\`\`bash
ui verify --workspace /path/to/repo --journal .ui/audit/...jsonl
\`\`\`
EOF

(
  cd "$out"
  for f in ./*; do
    [ -f "$f" ] || continue
    f="${f#./}"
    [ "$f" = "SHA256SUMS" ] && continue
    "${sha256_cmd[@]}" "$f"
  done >SHA256SUMS
)

printf 'audit bundle: %s\noutcome: %s (run rc=%s verify rc=%s secrets rc=%s)\n' \
  "$out" "$outcome" "$run_rc" "$verify_rc" "$secrets_rc"

if [ "$run_rc" -ne 0 ] || [ "$verify_rc" -ne 0 ]; then
  exit 1
fi
if [ "$secrets_rc" -ne 0 ] && [ "$allow_secrets" -eq 0 ]; then
  exit 1
fi
