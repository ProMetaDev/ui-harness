# Auditing the Auditor

## Task Validity and Run-to-Run Reliability in Agentic Code-Modification Benchmarks

> Workshop / technical report draft. Numbers are from a single model family and
> 10 repositories; this is a case study, not a universal benchmark claim.

## Abstract

Agentic code-modification benchmarks increasingly report a single success rate
for a model and harness. We audit the evaluation itself on a 10-repository,
40-task modification suite. We distinguish four failure sources: code behavior,
task specification/check mismatch, environment/budget constraints, and run-to-run
variance. Across three full runs of the same final configuration we observe
success rates of 38/40, 37/40 and 40/40; 35 tasks pass stably, none fail stably,
and 5 flip. A separate qwen3 14B baseline succeeds on 0/40 and leaves 13 tasks
"done with zero changes", while an audit guard (`--require-write`) eliminates
that silent class in the DeepSeek runs. We release the per-run CSV, per-task
stability table, and a validity rubric so that future work can report code
verification separately from answer formatting and budget exhaustion.

## 1. Introduction

Coding-agent evaluations often collapse:

- model capability;
- harness/tool behavior;
- task validity;
- verifier validity;
- budget;
- run-to-run variance.

into one number. This is especially risky for "auditable" harnesses, where the
claim is not only that the code changed, but that the process can be reviewed.

We ask:

- RQ1: how many failures are task/verifier failures?
- RQ2: how stable are task-level outcomes across repeated runs?
- RQ3: does an audit/write guard convert silent failures into explicit failures?
- RQ4: does an audit bundle let a reviewer reconstruct the failure?

## 2. Benchmark and harness

- 10 repositories: ripgrep, serde, flask, requests, axios, express, jq,
  json-c, cJSON, click;
- 4 modify tasks per repository;
- each task asks for a small function at the end of a named file, with exact
  START/END markers and a task-level verification script;
- harness records a hash-chained JSONL journal, task verification, changed-file
  snapshot and (in final runs) an audit bundle.

### 2.1 Failure labels

```text
success        status=success
taskVerify=0   code check passed
silent         reason=done and changed=0
answer_only    status=failed and taskVerify=0
budget         reason in {step_budget,budget}
code_fail      status=failed and taskVerify!=0
```

## 3. Data

`research/data/runs.csv` contains 240 task-level rows from six datasets:

| dataset | n | success | taskVerify | changed | silent | answer-only | budget |
|---|---:|---:|---:|---:|---:|---:|---:|
| qwen-r2-40 | 40 | 0 | 0 | 12 | 13 | 0 | 2 |
| deepseek-r2b-40 | 40 | 23 | 29 | 38 | 0 | 6 | 6 |
| deepseek-final40-38 | 40 | 33 | 35 | 39 | 0 | 2 | 4 |
| deepseek-final-full-38 | 40 | 38 | 39 | 40 | 0 | 1 | 1 |
| deepseek-final-full2-37 | 40 | 37 | 40 | 40 | 0 | 3 | 2 |
| deepseek-final-full3-40 | 40 | 40 | 40 | 40 | 0 | 0 | 0 |

Caveat: the final three runs use the same task family but small task-level
budget/definition changes; treat them as repeated practical runs, not a
controlled three-seed experiment.

## 4. Results

### 4.1 Silent failure

qwen3 14B:

- 0/40 strict success;
- 12/40 changed;
- 13/40 `done` with zero changes;
- 28/40 total zero-change including errors.

DeepSeek final runs:

- 0 silent failures;
- 40/40 changed in the final run;
- `--require-write` makes zero-write completion a non-zero `write_required`
  failure rather than a silent success.

This is evidence for the harness guard, but model capability is confounded:
qwen3 and DeepSeek differ in tool-calling behavior.

### 4.2 Task/verifier failures

A rule-based V1–V6 triage of the 40 tasks yields:

```text
valid:             34
valid_with_caveat:  0
unstable:           5
invalid:            1
```

- invalid: click-m01; prompt says empty string returns `""`, check expects `''`.
- 5 unstable: the flipped tasks.
- 34 valid under static V1–V3, observed V4/V5, and three-run V6.

- answer-only failures: code passes taskVerify but the final answer lacks a
  required function name/min length; status still fails.
- budget failures: code passes taskVerify but step/token budget ends the run.
- extra-file failures: code passes but temporary files remain.

These should not be counted as code capability without a separate column.
The triage is rule-based; a full human audit of all 40 remains future work.

### 4.3 Run-to-run variance

Three final runs: 38, 37, 40.

| stability | tasks |
|---|---:|
| stable pass | 35 |
| stable fail | 0 |
| flipped | 5 |

Flipped tasks:

- express-m04
- requests-m01
- ripgrep-m01
- serde-m02
- serde-m04

We repeated these five tasks three times with the frozen 0.4.0 binary and
`tasks-final`:

| task | success | taskVerify |
|---|---:|---:|
| express-m04 | 3/5 | 3/5 |
| requests-m01 | 3/5 | 3/5 |
| ripgrep-m01 | 3/3 | 3/3 |
| serde-m02 | 1/3 | 3/3 |
| serde-m04 | 3/3 | 3/3 |
| total | 13/19 | 15/19 |

`serde-m02` has two budget failures while its code check passes all three times.
`express-m04` and `requests-m01` have two code-failure runs each out of five.
`ripgrep-m01` and `serde-m04` become stable after task-level budgets.

Implication: a single run's 40/40 should not be reported as a stable 100%;
report per-task stability or repeated runs. Budget failures must be separated
from code failures.

## 5. Threats to validity

- Small N: 10 repos, 40 tasks, one task author.
- Model/provider confound: qwen vs DeepSeek is not a harness-only ablation.
- Task drift: final runs changed budgets and one task definition.
- Verifier environment: Rust/C toolchains and `/proc` differ across sandboxes.
- No human study: audit bundle usability is not yet measured.
- Selection bias: tasks are designed to be solvable at the end of a file.

## 6. Recommendations

1. Report `success`, `taskVerify`, `changed`, `silent`, `budget`,
   `answer_only` separately.
2. Freeze task/check fingerprints and binary SHA.
3. Run at least 3 repeats; report task-level flips.
4. Make answer requirements visible in the prompt or report them separately.
5. Use task-level budgets, not a global step increase.
6. Treat extra files as a first-class failure class.
7. Publish audit bundles and a verifier; don't ask reviewers to trust the model.

## 7. Conclusion

The main result is not "40/40". It is that **evaluation design and audit
semantics can move the headline number by more than the model difference**.
Agentic code benchmarks need task-validity and stability reporting alongside
success rates.

## Appendix A · Reproduce

```bash
python3 tools/research/inventory_runs.py
python3 tools/research/analyze_runs.py
python3 tools/research/task_table.py
python3 tools/research/task_validity.py
```
