---
name: auditable-change
description: Run one controlled code change in a workspace and produce a verifiable audit bundle (journal hash chain, diff, task, manifest, checksums). Use when a change must be reviewable after the fact.
---

# Auditable Change

Use this skill when a code change must leave **evidence**, not just a result.

It executes one task through `ui`, then packages:

- the task text;
- the model/tool journal (hash-chained JSONL);
- the actual diff;
- `ui verify` output;
- a manifest with commit/binary/task hashes;
- `SHA256SUMS`.

The bundle can be checked offline with `verify-bundle.sh` (checksums) and
`ui verify` (journal chain). It never auto-merges, pushes, or deploys.

## When to use

- A change needs a reviewable audit trail.
- A coding agent should be constrained to one task at a time.
- A human wants to see **what was attempted**, not just the final answer.
- Evidence must survive after the model session ends.

## When not to use

- You only need a quick local edit and do not need evidence.
- You need unattended production deployment.
- You expect a guarantee that the change is semantically correct.
  This skill proves **traceability**, not correctness.

## Workflow

1. Confirm the workspace and write the task to a file.
2. Run:

```bash
skills/auditable-change/scripts/audit-change.sh \
  --workspace /path/to/repo \
  --task-file /path/to/task.md \
  --ui /path/to/ui
```

3. Read `audit-bundle/report.md`.
4. If outcome is `success`, review `changes.diff` before applying/merging.
5. Verify:

```bash
skills/auditable-change/scripts/verify-bundle.sh \
  --bundle audit-bundle \
  --ui /path/to/ui \
  --workspace /path/to/repo
```

## Bundle

```text
audit-bundle/
├── manifest.json
├── task.md
├── journal.jsonl
├── changes.diff
├── changed-files.txt
├── verify.txt
├── replay.txt
├── answer.txt
├── report.md
└── SHA256SUMS
```

`manifest.json` contains no API keys and no provider command line.
It records only the model label, UI version/binary hash, repo commit, task
hash and outcome.

## Safety

- Defaults to `ui run --require-write`; a task that changes nothing is failed.
- Does not read `secrets/`, but runs `ui secrets` over the journal and spilled tool output;
  a hit makes the script exit 1 unless `--allow-secrets` was passed.
- Does not merge, push, tag, deploy or install dependencies.
- A failed run still produces a bundle; `outcome` is `failed`.
- The bundle is data, not a trusted executable; inspect scripts before running.

## Requirements

- `ui >= 0.4.0` (for `--require-write`).
- `bash`, `git`, and `sha256sum` or macOS `shasum`.
- `python3` only for manifest JSON generation (can be replaced by a small
  JSON writer; see `references/evidence-protocol.md`).

## Exit codes

- `0`: run completed and `ui verify` passed.
- `1`: run or verify failed, but a bundle was written.
- `2`: usage/preflight error, no bundle.

## References

- `references/evidence-protocol.md` — exact bundle fields and verification.
- `references/quickstart.md` — 5-minute demo.
- `examples/demo/` — tiny workspace and task.
