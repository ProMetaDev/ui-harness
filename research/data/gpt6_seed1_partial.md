# GPT-6-Astra seed1 partial (invalid as a complete seed)

The relay ran out of balance twice. The second run completed all 40 task slots,
but many are provider errors, not model outcomes:

```text
rows:                40
strict success:      29
taskVerify:          38
write_required:       1  (real model behavior)
provider failures:   10  (fetch failed / HTTP 403 insufficient balance)
```

The 10 provider failures are **not** model failures. This file is preserved for
the failure taxonomy, not for a GPT-6 success-rate claim.

Files:

```text
gpt6_seed1_partial40.csv
gpt6_runs_partial_403.csv   (earlier 20-row fragment)
```

Do not put GPT-6 in the model-comparison table until the relay is stable and a
complete seed is rerun.
