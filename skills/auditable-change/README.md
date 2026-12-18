# auditable-change

A portable Agent Skill that runs one controlled code change and emits a
self-contained audit bundle.

## Why

Most coding agents produce a diff and a chat transcript. Neither is enough when
someone later asks:

- Which task was actually executed?
- Which model/binary/commit produced this?
- What did the agent read and write?
- Can the evidence be checked without trusting the agent?

This skill wraps `ui` and produces an evidence bundle with a hash-chained
journal, task hash, git diff, manifest and checksums.

## Quick start

```bash
skills/auditable-change/scripts/audit-change.sh \
  --workspace /path/to/repo \
  --task-file /path/to/task.md \
  --ui /path/to/ui \
  --out /tmp/audit-bundle
```

See `references/quickstart.md`.

## Verify

```bash
skills/auditable-change/scripts/verify-bundle.sh \
  --bundle /tmp/audit-bundle \
  --ui /path/to/ui \
  --workspace /path/to/repo
```

## Non-goals

- It does not prove the change is correct.
- It does not merge, push, tag, deploy or install dependencies.
- It does not protect against a malicious `ui` binary; pin and verify the binary.

## Compatibility

- Skill format: `SKILL.md` + scripts (portable to Agent Skills-style runtimes).
- Runtime: `ui >= 0.4.0`.
- OS: Linux/macOS shell; Windows via WSL/Git Bash.
- On macOS the scripts fall back to `shasum -a 256` and avoid GNU-only `find -printf`.

## Publishing checklist

- [ ] `SKILL.md` frontmatter has `name` and `description`.
- [ ] scripts are executable and `bash -n` clean.
- [ ] demo bundle passes `sha256sum -c` and `ui verify`.
- [ ] README/quickstart contain no private paths or keys.
- [ ] version compatibility is stated.
- [ ] release tag and checksums are published with the package.
