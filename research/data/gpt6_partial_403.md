# GPT-6-Astra relay: partial run (invalid for analysis)

The relay smoke test passed on `axios-m01`:

```text
status=success
calls=4
changed=1
tokens=26085
```

The full 40-task run then hit:

```text
HTTP 403: {"error":{"message":"insufficient balance","type":"billing_error"}}
```

The partial `gpt6_runs_partial_403.csv` is **not** used in the paper: failures
are provider billing errors, not model behavior. Recharge the relay before
rerunning. The runner stores each repo report under
`/home/fairy/gpt6-runs/seedN/<repo>/report.json`.
