# Fusion pilot: planner vs executor

> 2026-12-15 · UI 0.5.2 · GPT-6.3-Astra planner + DeepSeek Flash executor
> Status: pilot only, not a release gate.

## Question

Can a frontier planner plus a cheap executor produce the same task success at
lower cost than a frontier-only run?

## Setup

Two multi-file tasks, both requiring:

- implementation in `lib/format.js`;
- new tests in `test/format.test.js`;
- README and quickstart updates;
- `node test/format.test.js` passing.

Base files: `base/`; tasks: `tasks/`; check: `checks/check.py`.

Three configurations:

```text
A: GPT-6.3-Astra only
B: DeepSeek Flash only
C: GPT-6.3-Astra planner + DeepSeek Flash executor (--fusion)
```

Same binary: `ui 0.5.2`. All runs in isolated workspace copies.

## Results

### formatBytes

| config | success | steps | tool calls | total tokens |
|---|---:|---:|---:|---:|
| GPT only | yes | 14 | 18 | 89,028 |
| DeepSeek only | yes | 21 | 25 | 86,820 |
| fusion | yes | 17 | 22 | 117,380 |

Fusion role split:

```text
planner:  23,886
executor: 74,564
```

### parseDuration

| config | success | steps | tool calls | total tokens |
|---|---:|---:|---:|---:|
| GPT only | yes | 16 | 20 | 70,284 |
| DeepSeek only | yes | 12 | 21 | 62,952 |
| fusion | yes | 16 | 23 | 103,954 |

Fusion role split:

```text
planner:  21,709
executor: 62,330
```

## Cost interpretation

Token counts are not bills. Let `P` = planner price per token and `C` =
executor price per token.

```text
fusion = planner_tokens * P + executor_tokens * C
gpt    = gpt_tokens * P
```

For these two tasks, fusion beats GPT-only if approximately:

```text
formatBytes:  P/C > 1.14
parseDuration: P/C > 1.28
```

At P/C = 2, fusion is ~25–31% cheaper than GPT-only on these two tasks. At
P/C = 5, it is ~51–56% cheaper. Against DeepSeek-only, fusion is not cheaper
in these runs; its value is retaining frontier planning while making execution
cheap.

## Honest limits

- Two tasks, one run each; not statistically meaningful.
- No reviewer or escalation in `--fusion`.
- Planner cost is still ~20% of fusion total; compact planner was used.
- The executor can repeat verification; max-step control matters.
- Pricing ratio must come from the actual relay; token counts alone do not
  establish cost savings.
- This pilot does not establish equal effect on harder tasks, only that both
  tasks passed.

## Reproduction

```bash
# workspace: copy base, write task.md from tasks/, then:
UI_MODEL_CMD=... ui run --workspace . --task-file task.md --yes
# fusion:
UI_PLANNER_MODEL_CMD=... UI_EXECUTOR_MODEL_CMD=... \
  ui run --fusion --workspace . --task-file task.md --yes
```

For `--fusion`, `model/response` carries `usageByRole`:

```json
{"usageByRole":[{"role":"planner","tokens":23886},{"role":"executor","tokens":74564}]}
```

## Next needed

- 5–10 tasks × 3 seeds;
- reviewer and escalation;
- real price table;
- cost per successful task.
