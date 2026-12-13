# The Checker Is Part of the Benchmark

## Task Validity and Run-to-Run Reliability in Agentic Code-Modification Benchmarks

Status: technical-report draft · not peer reviewed.

## Abstract

Agentic code-modification benchmarks increasingly report a single success rate for a
model–harness pair. We audit the evaluation itself on a 10-repository, 40-task
modification suite. We separate four failure sources: code behavior, task
specification/check mismatch, environment and budget constraints, and run-to-run
variance. Across three complete runs of the same final configuration we observe
38/40, 37/40, and 40/40 strict successes. Thirty-five tasks pass in all three runs,
none fail in all three, and five flip. Repeating the five flipped tasks 19 times
yields 13 strict successes and 15 code-verification successes; repeating ten
stable tasks 30 times yields 26 strict successes but 30/30 code-verification
successes. Across 49 repeats: 39/49 strict, 45/49 taskVerify. Three GPT-6 seeds
yield 100/120 strict and 114/120 taskVerify, with protocol, write-required, and
budget failures contributing to the gap. A corrected v2 set scores 74/120, but
a same-provider v1 control also drops to 28/40; the difference is provider drift,
not the correction. A qwen3 14B baseline
succeeds on 0/40 and leaves 13 tasks "done" with zero file changes; an audit guard
(`--require-write`) makes that silent class an explicit failure in DeepSeek runs.
The central finding is that task validity, budget policy, and answer formatting can
move the headline number by more than the model difference. We release per-run data,
per-task stability labels, and a validity rubric.

## 1. Introduction

Coding-agent evaluations usually collapse model capability, harness behavior, task
validity, verifier validity, budget, and variance into one number. The collapse is
convenient but misleading. A code change can be semantically correct while the task
check fails; a task can be impossible under its own budget; and the same task can
flip between runs. For an "auditable" harness the problem is sharper: the claim is
not only that a change occurred, but that the process can be reconstructed.

This report asks four questions:

- **RQ1.** How many failures are task/verifier failures rather than code failures?
- **RQ2.** How stable are task-level outcomes across repeated runs?
- **RQ3.** Does a write guard convert silent failures into explicit failures?
- **RQ4.** Can an audit bundle reconstruct the failure without trusting the model?

We study a 40-task code-modification benchmark over ten repositories, using an
audit-first harness that records a hash-chained JSONL journal, task verification,
workspace snapshots, and an optional evidence bundle.

## 2. Related work

### 2.1 Code and repository benchmarks

Code-generation benchmarks such as HumanEval (Chen et al., 2021) and MBPP
(Austin et al., 2021) evaluate isolated functions. Repository-level benchmarks
such as SWE-bench (Jimenez et al., 2024) evaluate issue resolution in real
repositories. These benchmarks are usually scored by test execution and report
pass@k or resolve rates; the task/check pair is treated as ground truth.

### 2.2 Agent benchmarks

AgentBench (Liu et al., 2023) and WebArena (Zhou et al., 2023) evaluate
multi-step tool use in interactive environments. ReAct (Yao et al., 2023) and
ToolLLM (Qin et al., 2024) study reasoning/acting and tool-use trajectories.
These lines report end-task success, but do not usually separate code
verification from budget, answer-format, and workspace-hygiene failures.

### 2.3 Evaluation validity and evidence

Our work is complementary: we do not propose a new model or a new benchmark. We
audit an existing 40-task suite and report the evaluation artifacts that are
usually left out: task/check conflicts, budget-induced false negatives,
answer-only failures, workspace hygiene, and per-task flip rates. We also
connect these labels to an audit bundle that can be checked after the session.

## 3. Benchmark and harness

### 3.1 Tasks and repositories

The suite contains ten repositories:

```text
ripgrep, serde, flask, requests, axios,
express, jq, json-c, cJSON, click
```

Each repository contributes four modification tasks. A task asks for a small
function at the end of a named file, with an exact signature and START/END markers.
A task-specific Python checker extracts the marked block, compiles/executes it with
the repository's language runtime, and asserts behavior. Prompts request a final
answer of at least 80 characters; the expected answer name and behavioral
constraints are part of the task metadata.

### 3.2 Harness

The harness runs one task per process, records a hash-chained JSONL journal for every
model/tool step, and verifies the chain after the run. It can require a successful
write (`--require-write`), which prevents a turn from ending "successfully" after no
file was changed. Final runs also record a structured answer, changed-file snapshot,
and an evidence bundle containing the journal, diff, verification output, task hash,
binary hash, and checksums.

### 3.3 Failure labels

For each task-level record we compute:

```text
success        status == success
taskVerify=0   the task checker passed
silent         reason == done and changed == 0
answer_only    status != success and taskVerify == 0
budget         reason in {step_budget, budget}
code_fail      status != success and taskVerify != 0
```

These labels are deliberately orthogonal. A budget failure can have taskVerify=0;
an answer-only failure has correct code but a non-conforming final answer.

## 4. Method

### 4.1 Data collection

We inventory six datasets containing 240 task-level runs:

| dataset | n | success | taskVerify | changed | silent | answer-only | budget |
|---|---:|---:|---:|---:|---:|---:|---:|
| qwen-r2-40 | 40 | 0 | 0 | 12 | 13 | 0 | 2 |
| deepseek-r2b-40 | 40 | 23 | 29 | 38 | 0 | 6 | 6 |
| deepseek-final40-38 | 40 | 33 | 35 | 39 | 0 | 2 | 4 |
| deepseek-final-full-38 | 40 | 38 | 39 | 40 | 0 | 1 | 1 |
| deepseek-final-full2-37 | 40 | 37 | 40 | 40 | 0 | 3 | 2 |
| deepseek-final-full3-40 | 40 | 40 | 40 | 40 | 0 | 0 | 0 |

![Figure 1: outcomes by run](figures/fig1-runs.svg)

*Figure 1. Task outcomes by run. The 40/40 run is the last of three, not a
stable property: earlier runs contain budget, model-error, and code failures.*

### 4.2 Validity rubric

We label each task on six dimensions:

- **V1 spec–check consistency**: prompt and checker assert the same behavior.
- **V2 answer visibility**: answer requirements are visible or separately reported.
- **V3 environment reproducibility**: required runtime/compiler is known and stable.
- **V4 budget sufficiency**: the task can be completed under its budget.
- **V5 workspace hygiene**: extra files are specified and detected.
- **V6 stability**: repeated runs agree.

A structured **LLM-assisted review** of all 40 tasks (four independent reviewer
agents, ten tasks each, with quoted prompt/check evidence) yields:

```text
valid:              31
valid_with_caveat:   3
unstable:            5
invalid:             1
```

`click-m01` is invalid: the prompt says an empty string returns `""`, while the
checker asserts `''`. Three tasks are valid-with-caveat:

- `flask-m03`: the checker never verifies the required constant-time/XOR
  behavior, so `left == right` passes while violating the prompt.
- `requests-m02`: the Python checker keeps only the target `FunctionDef` and
  executes it with `namespace = {}`; a module-level `import urllib.parse` inside
  the marker block is discarded, although the prompt says to use it. The
  function must be self-contained, but the prompt does not say so.
- `serde-m01`: the checker compiles with bare `rustc` and no `--cfg feature`;
  a `cfg(feature = ...)` guard can compile the function out.

`express-m04` has a V1 ambiguity: `-1` is both a non-`^[0-9]+$` item (which the
prompt says to lowercase) and a negative number (which it says to reject); the
check enforces rejection.

A separate automated V1 structural check found that all 40 tasks contain their
checker's START/END/SIGNATURE constants in the prompt (40/40, zero missing);
this does not prove semantic equivalence.

### 4.2.1 Corrected v2 task set

We materialize a v2 task set that fixes the identified validity defects:

- `click-m01`: prompt now says empty string returns `''`;
- Python checks keep the whole marker block, so module-level imports/helpers are
  no longer silently discarded;
- `flask-m03`: checker requires XOR accumulation in a loop;
- `serde-m01`: prompt forbids `cfg`/feature gating and requires bare `rustc`;
- `express-m04`: prompt explicitly says `-1` is rejected, not lowercased.

The corrected checks pass three synthetic implementations (empty-string shell
quote, XOR constant-time compare, `urllib.parse` import at module level). The v1
results remain the main observational data; v2 is the construct-valid set for
the next round of model runs.

### 4.3 Repeats

We repeat the five flipped tasks with the frozen 0.4.0 binary and final task set.
Two tasks (express-m04, requests-m01) are repeated five times; the others three
times. We also repeat ten stable tasks three times as a baseline. All runs use
the same provider and task-level budgets.

## 5. Results

### 5.1 Run-to-run variance

Three complete runs produce 38, 37, and 40 successes. The per-task stability table:

| stability | tasks |
|---|---:|
| stable pass | 35 |
| stable fail | 0 |
| flipped | 5 |

Wilson 95% intervals make the instability visible: 38/40 is 95.0% [83.5, 98.6],
37/40 is 92.5% [80.1, 97.4], and 40/40 is 100% [91.2, 100]. The intervals
overlap; a single run cannot establish a stable 100%.

![Figure 2: task-level stability](figures/fig2-stability.svg)

*Figure 2. Thirty-five tasks pass in all three final runs; five flip; none fail
in all three.*

Flipped tasks:

```text
express-m04-ParseTrustProxy       [F, T, T]
requests-m01-unquote_filename     [T, F, T]
ripgrep-m01-parse_binary_size    [T, F, T]
serde-m02-json_escape            [T, F, T]
serde-m04-common_char_prefix     [F, T, T]
```

### 5.2 Repeating flipped tasks

| task | success | taskVerify |
|---|---:|---:|
| express-m04 | 3/5 | 3/5 |
| requests-m01 | 3/5 | 3/5 |
| ripgrep-m01 | 3/3 | 3/3 |
| serde-m02 | 1/3 | 3/3 |
| serde-m04 | 3/3 | 3/3 |
| total | 13/19 | 15/19 |

![Figure 3: flipped-task repeats](figures/fig3-repeats.svg)

*Figure 3. Success and taskVerify for the five flipped tasks. serde-m02 has
three taskVerify passes but only one strict success because of budget.*

Across the 49 repeats, strict success is 39/49 = 79.6% [66.4, 88.5] and
taskVerify is 45/49 = 91.8% [80.8, 96.8]. The gap is the budget/answer/workspace
failure class, not code behavior.

`serde-m02` fails twice on budget while its checker passes all three times.
`express-m04` and `requests-m01` each have two code-failure runs out of five.
`ripgrep-m01` and `serde-m04` become stable after task-level budgets.

### 5.3 Stable-task repeats

We also repeat ten tasks that passed in all three final runs, three times each:

| task | success | taskVerify |
|---|---:|---:|
| axios-m01 | 3/3 | 3/3 |
| cJSON-m01 | 3/3 | 3/3 |
| click-m02 | 3/3 | 3/3 |
| express-m01 | 3/3 | 3/3 |
| flask-m01 | 3/3 | 3/3 |
| jq-m02 | 2/3 | 3/3 |
| json-c-m02 | 3/3 | 3/3 |
| requests-m02 | 2/3 | 3/3 |
| ripgrep-m02 | 1/3 | 3/3 |
| serde-m03 | 3/3 | 3/3 |
| total | 26/30 | 30/30 |

All 30 runs pass the code checker; four are strict failures on `step_budget`.
This is the cleanest demonstration that status and taskVerify measure different
things: budget policy alone turns a 30/30 code-correct set into 26/30 strict
success. Combined with the flipped-task repeats, the repeat study contains
49 runs with 39 strict successes and 45 taskVerify passes.

`ripgrep-m02` is the worst case: 1/3 success, 3/3 taskVerify, two budget failures,
and one run with `changed=3` (extra files).

#### 5.3.1 Second model: GPT-6-Astra

We ran all 40 tasks three times with GPT-6-Astra via an OpenAI-compatible relay.
Raw strict successes were 29/40, 23/40, and 18/40; most failures were relay
protocol errors, not code failures. We retried only `model_error` tasks with a
higher adapter retry budget and merged those observations:

| seed | strict success | taskVerify |
|---|---:|---:|
| 1 | 33/40 | 37/40 |
| 2 | 33/40 | 38/40 |
| 3 | 34/40 | 39/40 |
| total | 100/120 (83.3%) | 114/120 (95.0%) |

The 20 strict failures are 7 `model_error`, 6 `write_required`, 6 `done` but
failing an expectation, and 1 budget. Only 6 of 120 fail the code checker, and
they concentrate in `jq-m01` and the serde tasks.

DeepSeek's three final runs are 115/120 strict (95.8%) and 119/120 taskVerify
(99.2%). Its five strict failures are three budget/step failures, one code
failure (`express-m04`), and one extra-file failure (`ripgrep-m01`). So the
failure mix differs: GPT-6 loses more to protocol/write-required; DeepSeek loses
more to budget on this task set.

A one-sided Fisher exact test gives p = 0.0012 for strict success
(100/120 vs 115/120) and p = 0.060 for taskVerify (114/120 vs 119/120). We
report these descriptively, not as a controlled model effect: the GPT-6 result
is **after** provider-error retries and both provider and retry policy differ.
The relay's protocol/billing instability is itself a reproducibility finding.

#### 5.3.2 Corrected v2 and provider drift

We built a construct-valid v2 set (Section 4.2.1) and ran it with DeepSeek for
three seeds: **74/120 strict (61.7%) and 113/120 taskVerify (94.2%)**. That is
far below the historical v1 result of 115/120 and 119/120.

| v2 seed | strict | taskVerify |
|---|---:|---:|
| 1 | 22/40 | 37/40 |
| 2 | 25/40 | 37/40 |
| 3 | 27/40 | 39/40 |
| total | 74/120 | 113/120 |

To separate a task-set effect from provider drift, we reran the **original v1
tasks** with the same current provider, one seed: **28/40 strict (70%) and
38/40 taskVerify (95%)**. The historical v1 runs were 40/40, 38/40, and 37/40
strict. The same tasks therefore lost roughly 20 strict points between the
historical and current provider sessions.

We do **not** attribute the v2 drop to the corrections. The corrected checks
change a few task semantics, but the v1 control drops in the same direction.
The honest reading is that provider/model behavior changed between sessions;
v2 must be rerun in a stable provider window before claiming improvement. This
is a reproducibility finding, not a model ranking.

### 5.4 Silent failure and the write guard

qwen3 14B:

- 0/40 strict success;
- 12/40 changed;
- 13/40 `done` with zero changes;
- 28/40 total zero-change including errors.

DeepSeek final runs:

- 0 silent failures;
- 40/40 changed in the final run;
- `--require-write` returns a non-zero `write_required` outcome instead of a
  silent success.

The comparison is confounded by model and provider differences; it supports the
guard's mechanism, not a model ranking.

### 5.5 Task/verifier failures

Examples:

- click-m01: prompt/check empty-string conflict;
- answer-only: code passes taskVerify but final answer lacks a required name/min
  length;
- budget: code passes taskVerify but the run ends on step/token budget;
- extra files: code passes but a temporary directory remains in the workspace.

These should be separate columns, not folded into code capability.

### 5.6 Case study: a reviewable bundle

`research/examples/audit-bundle-real/` is a real bundle produced by the
`auditable-change` skill on the public `axios` repository with DeepSeek:

```text
outcome:      success
run.rc:       0
verifyRc:     0
journal:      76 events, 1 turn, 9 tool calls
changed:      only lib/utils.js
task hash:    422952187e4f59fb...
ui sha256:    37b5a013b065...
repo commit:  9e7f567bc2a6...
```

The bundle contains:

- `manifest.json` with UI SHA-256, repo commit, task hash, outcome;
- `journal.jsonl` with the hash-chained tool/effect events;
- `changes.diff` showing the exact `lib/utils.js` edit;
- `verify.txt` showing a complete chain with no open turn/tool;
- `SHA256SUMS` that verifies every file.

For a reviewer, the bundle answers four questions without trusting the model:

1. what task was run (`task.md` + hash);
2. what code changed (`changes.diff`);
3. what the harness observed (`journal.jsonl`);
4. whether the evidence was modified (`SHA256SUMS`, `ui verify`).

`research/examples/audit-bundle/` remains a minimal mock-model fixture
(25 events, 3 tool calls) for readers who want to inspect the format without
provider access.

Neither bundle establishes semantic correctness. They are case studies of
reviewability, not correctness proofs; a human still reviews the diff and runs
the repository tests. The real bundle covers one repository and one provider.

### 5.7 Answers to the research questions

| RQ | Answer |
|---|---|
| RQ1 | 1 task is invalid (`click-m01`); 3 are valid-with-caveat; 5 are unstable; answer-only, budget, and extra-file failures occur in the final runs. |
| RQ2 | 35/40 tasks stable-pass, 0 stable-fail, 5 flip; 49 repeats yield 39 strict successes and 45 taskVerify passes. |
| RQ3 | qwen3 has 13 `done`-with-zero-change runs; DeepSeek final runs have 0 silent failures under `--require-write`. |
| RQ4 | A 25-event bundle with manifest, journal, diff, verify, and checksums lets a reviewer reconstruct the change without trusting the model; it does not prove semantic correctness. |

## 6. Discussion

### 6.1 What should be reported

We recommend a minimum table:

```text
task validity | success | taskVerify | changed | silent | budget | answer-only
```

and a task-level stability table across at least three repeats. A single 40/40
should not be described as "100% reliable".

### 6.2 Implication for agent harnesses

An audit-first harness makes two contributions visible:

1. It turns silent no-write completion into an explicit failure.
2. It provides the evidence needed to distinguish code, budget, answer, and
   workspace failures.

Neither contribution is captured by a bare success rate.

### 6.3 Evaluation design is part of the result

The 40-task suite moved from 0/40 to 40/40 across models and harness changes, but
the repeated flipped tasks show that the last few points are not stable. A paper
that reports only the best run would overstate reliability; a paper that reports
only the mean would hide which tasks are unstable.

## 7. Threats to validity

- **Small sample**: 10 repositories, 40 tasks, one task author.
- **Model/provider confound**: qwen vs DeepSeek is not a harness-only ablation.
- **Task drift**: final runs changed task-level budgets and one task definition.
- **Verifier environment**: Rust/C toolchains and `/proc` differ across sandboxes.
- **No human study**: audit-bundle usability is not measured.
- **Selection bias**: tasks are designed to be small and appendable.
- **LLM-assisted validity review**: the 40-task review was structured and
  evidence-backed, but the reviewers were LLM agents, not human domain experts;
  inter-rater agreement with humans is future work.
- **Tool visibility bug**: 0.4.0's `grep(path=<single file>)` dropped matches
  because GNU grep omits the filename for a single file and the result filter
  failed closed. It is fixed in 0.4.1 and has a regression test. Historical runs
  that queried a single file can under-report available context; this is a
  harness limitation, not a model failure.
- **Provider drift**: the v1 control and v2 runs happened in different provider
  sessions; the same v1 tasks lost about 20 strict points. Cross-session
  comparisons are therefore descriptive, not causal.

## 8. Conclusion

The headline of an agentic code benchmark is not a stable property of the model
alone. On our suite, task validity, budget policy, answer checks, workspace hygiene,
and run-to-run variance account for a meaningful part of the observed failures.
A corrected task set cannot be evaluated across provider drift without a
same-provider control: our v1 control dropped in the same direction as v2.
Audit-first harnesses can make these failure modes explicit, but only if evaluation
reports them separately. We release the run inventory, task table, validity rubric,
and repeat results to make this kind of audit reproducible.

## References

- Austin et al. Program Synthesis with Large Language Models. 2021.
- Chen et al. Evaluating Large Language Models Trained on Code. 2021.
- Jimenez et al. SWE-bench: Can Language Models Resolve Real-World GitHub Issues? 2024.
- Liu et al. AgentBench: Evaluating LLMs as Agents. 2023.
- Qin et al. ToolLLM: Facilitating Large Language Models to Master 16000+ Real-world APIs. 2024.
- Yao et al. ReAct: Synergizing Reasoning and Acting in Language Models. 2023.
- Zhou et al. WebArena: A Realistic Web Environment for Building Autonomous Agents. 2023.
