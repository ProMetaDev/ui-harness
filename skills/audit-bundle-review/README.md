# audit-bundle-review

A text-only companion skill for `auditable-change`.

It reviews an existing audit bundle without requiring the `ui` binary or a
provider. It is suitable for runtimes that only deliver `SKILL.md` text.

## Use

Give the agent an `audit-bundle/` and ask for a review. Expected evidence:

```text
manifest.json, task.md, journal.jsonl, changes.diff,
changed-files.txt, verify.txt, replay.txt, answer.txt,
report.md, SHA256SUMS
```

## What it does

- checks manifest invariants;
- checks checksum instructions;
- compares diff to task;
- separates code/budget/answer/workspace/evidence failures;
- produces a merge recommendation.

## What it does not do

- run the original agent;
- prove semantic correctness;
- verify the hash chain without `ui` and the workspace.

## Why it exists

It fits marketplace delivery models that only ship text skills. It is also a
lead-in to `auditable-change`, which produces the bundle in the first place.
