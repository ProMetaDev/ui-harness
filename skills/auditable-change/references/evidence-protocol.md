# Evidence protocol

The bundle is a directory of immutable files plus one checksum file.
It is intentionally boring: every verifier can be implemented in a few lines.

## Required files

| file | meaning |
|---|---|
| `manifest.json` | identity and outcome |
| `task.md` | exact task text |
| `journal.jsonl` | `ui` hash-chained event log |
| `changes.diff` | git diff after the run |
| `changed-files.txt` | `git status --porcelain` |
| `verify.txt` | `ui verify` output |
| `replay.txt` | `ui replay` output |
| `answer.txt` | final model answer |
| `report.md` | human-readable summary |
| `SHA256SUMS` | checksums for every file above |

`changes.diff` is `git diff`, so untracked files are listed in
`changed-files.txt` but not in the diff. This is deliberate: the skill never
silently adds files to git.

## manifest.json

```json
{
  "schema": 1,
  "skill": "auditable-change@0.1.0",
  "ui": {"version": "ui 0.4.0 ...", "sha256": "..."},
  "repo": {"path": "/abs/repo", "commit": "...", "dirtyBefore": "no"},
  "task": {"sha256": "...", "file": "task.md"},
  "run": {"rc": 0, "verifyRc": 0},
  "outcome": "success",
  "modelLabel": "unspecified",
  "createdAt": "2026-12-05T...Z",
  "journal": ".ui/audit/audit-...jsonl",
  "changedFiles": [" M file"],
  "providerCommandRecorded": false,
  "notes": ["..."]
}
```

Rules:

- `outcome=success` requires `run.rc == 0` and `run.verifyRc == 0`.
- `providerCommandRecorded` must be `false`; never store API keys or the
  provider command line.
- Paths are recorded for evidence; the bundle may reveal private repository
  names. Redact the bundle before publishing.
- `dirtyBefore=yes` means the run started on a dirty workspace; the diff is
  still useful but cannot be attributed solely to this run.

## Offline verification

```bash
sha256sum -c SHA256SUMS
python3 - <<'PY'
import json
m=json.load(open("manifest.json"))
assert m["outcome"] in ("success","failed")
assert m["providerCommandRecorded"] is False
print("manifest ok", m["outcome"])
PY
```

Journal chain verification needs the original workspace and `ui`:

```bash
ui verify --workspace /path/to/repo --journal .ui/audit/audit-...jsonl
```

If the workspace is gone, checksums still prove the bundle was not modified
after creation; they do not prove the journal chain by themselves.
