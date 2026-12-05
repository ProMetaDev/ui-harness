# Stable-task repeats: 10 tasks × 3 runs

Fixed 0.4.0 + `tasks-final`, DeepSeek.

| task | success | taskVerify | notes |
|---|---:|---:|---|
| axios-m01 | 3/3 | 3/3 | |
| cJSON-m01 | 3/3 | 3/3 | |
| click-m02 | 3/3 | 3/3 | |
| express-m01 | 3/3 | 3/3 | |
| flask-m01 | 3/3 | 3/3 | |
| jq-m02 | 2/3 | 3/3 | 1 step_budget |
| json-c-m02 | 3/3 | 3/3 | |
| requests-m02 | 2/3 | 3/3 | 1 step_budget |
| ripgrep-m02 | 1/3 | 3/3 | 2 step_budget, one changed=3 |
| serde-m03 | 3/3 | 3/3 | |
| **total** | **26/30** | **30/30** | |

## Finding

All 30 runs have `taskVerify=0`: the code was correct every time.
Four runs still fail on `step_budget`; no code failure occurred.

This is the cleanest evidence for the paper's main claim:

> **taskVerify and status measure different things.**
> Budget policy alone can turn a 30/30 code-correct set into 26/30 strict success.

`ripgrep-m02` is the worst case: 1/3 success, 3/3 taskVerify, two budget
failures, and one changed=3 run (extra files).
