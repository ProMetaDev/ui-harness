# 40-task LLM-assisted validity review

Review method: 4 groups × 10 tasks, each reviewed by an independent LLM reviewer.
Each reviewer read the prompt, `expect` JSON, and the actual check source, then
assigned V1–V6 with a quoted evidence line. This is structured LLM-assisted
review, not human expert review. `tools/research/merge_validity.py` enforces full 40-task coverage and
writes `task_validity_reviewed.csv`.

## Distribution

```text
valid:              31
valid_with_caveat:   3
unstable:            5
invalid:             1
```

## Non-valid tasks

### invalid

- `click-m01-shell_quote`: prompt says empty string returns `""`; check asserts
  `"" -> "''"`. A prompt-faithful implementation fails.

### valid_with_caveat

- `flask-m03-constant_time_equal`: check only asserts outputs; it never checks
  the prompt's "no short-circuit element comparison / XOR accumulation"
  requirement, so `left == right` passes while violating the spec.
- `requests-m02-auth_origin`: the Python check keeps only the target
  `FunctionDef` and executes with `namespace = {}`. A module-level
  `import urllib.parse` inside the START/END block is discarded, although the
  prompt says to use `urllib.parse`. The def must be self-contained, but the
  prompt does not say so.
- `serde-m01-utf8_prefix`: check compiles the block with bare
  `rustc --edition=2021` and no `--cfg feature`; a `cfg(feature = ...)` guard
  can compile the function out. Prompt does not mention feature gating.

### unstable

- `express-m04-ParseTrustProxy`: V1 concern (the prompt says a non-`^[0-9]+$`
  item is lowercased, but also says reject negatives; `-1` is ambiguous);
  repeated 3/5 success.
- `requests-m01-unquote_header_filename`: V1 concern (same Python
  `namespace={}` import loss); 3/5 success.
- `ripgrep-m01-parse_binary_size`: extra-file failure in one final run;
  3/3 success in repeats after task-level limits.
- `serde-m02-json_escape`: budget failures; 1/3 success but 3/3 taskVerify.
- `serde-m04-common_char_prefix`: budget failures; 3/3 success in repeats.

## Systematic finding

The Python check harness keeps only the target function:

```python
module = ast.Module(body=[fn], type_ignores=[])
namespace = {}
exec(compile(module, TARGET, "exec"), namespace)
```

Any module-level import or helper inside the marker block is silently
discarded. This is a **task/check validity** issue, not a model failure. It is
visible in `requests-m01` / `requests-m02`; other Python tasks happen not to
need module-level imports.
