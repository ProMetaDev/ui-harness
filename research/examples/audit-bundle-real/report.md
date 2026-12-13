# Audit bundle

- outcome: **success**
- run rc: 0
- verify rc: 0
- repo commit: 9e7f567bc2a6c4e26a4200a7860ef3590252351d
- repo dirty before: no
- ui: ui 0.4.1 (commit unknown, built 2026-12-11)
- model label: DeepSeek (real audit bundle)
- task sha256: 422952187e4f59fb4d93c1f17c177a3fd089b1ffa1b4d81efbdb2a0e9a54a279
- created: 2026-12-13T02:25:01Z

## Files

- `manifest.json` — hashes, commit, version, outcome
- `task.md` — exact task text
- `journal.jsonl` — hash-chained tool journal
- `changes.diff` — git diff (untracked files are not included)
- `changed-files.txt` — git status
- `verify.txt` — ui verify output
- `replay.txt` — ui replay output
- `run.stdout` / `run.stderr` — raw CLI output (may contain workspace data)
- `answer.txt` — final model answer
- `SHA256SUMS` — checksums

## What this proves

The bundle proves that this task was run in this workspace, against this UI
binary, and that the journal chain verifies. It does **not** prove the change
is semantically correct; review `changes.diff` and the task's own tests.

## Verify offline

```bash
sha256sum -c SHA256SUMS
```

If you have the original workspace and UI:

```bash
ui verify --workspace /path/to/repo --journal .ui/audit/...jsonl
```
