# Audit bundle

- outcome: **success**
- run rc: 0
- verify rc: 0
- repo commit: 98f232159bddf329a934389f2181d84ab8119ec9
- repo dirty before: no
- ui: ui 0.4.0 (commit unknown, built 2026-12-04)
- model label: unspecified
- task sha256: 5b2ac6a0c0c7a9ea50b40a3dd0603916cb01d86b03d4be65812085e70ec6e18f
- created: 2026-12-07T11:54:40Z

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
