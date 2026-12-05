# Run inventory summary

| dataset | n | success | taskVerify | changed | silent | answer-only | budget |
|---|---:|---:|---:|---:|---:|---:|---:|
| qwen-r2-40 | 40 | 0 | 0 | 12 | 13 | 0 | 2 |
| deepseek-r2b-40 | 40 | 23 | 29 | 38 | 0 | 6 | 6 |
| deepseek-final40-38 | 40 | 33 | 35 | 39 | 0 | 2 | 4 |
| deepseek-final-full-38 | 40 | 38 | 39 | 40 | 0 | 1 | 1 |
| deepseek-final-full2-37 | 40 | 37 | 40 | 40 | 0 | 3 | 2 |
| deepseek-final-full3-40 | 40 | 40 | 40 | 40 | 0 | 0 | 0 |

## Cross-run flips (3 final runs)

Tasks: 40; stable pass: 35; stable fail: 0; flipped: 5

Flipped tasks:

- `express-m04-ParseTrustProxy`: [False, True, True]
- `requests-m01-unquote_header_filename`: [True, False, True]
- `ripgrep-m01-parse_binary_size`: [True, False, True]
- `serde-m02-json_escape`: [True, False, True]
- `serde-m04-common_char_prefix`: [False, True, True]
