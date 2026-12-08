# GPT-6 subset vs DeepSeek final runs

| task | DeepSeek (3 runs) | GPT-6 | GPT reason |
|---|---:|---:|---|
| axios-m01-JoinUrlPath | 3/3 | failed | model_error |
| cJSON-m01-json_number_valid | 3/3 | failed | budget |
| click-m01-shell_quote | 3/3 | success | done |
| express-m02-EscapeRegex | 3/3 | success | done |
| flask-m01-parse_qvalue | 3/3 | success | done |
| jq-m02-glob_match | 3/3 | failed | budget |
| json-c-m02-pointer_unescape | 3/3 | failed | model_error |
| requests-m02-auth_origin | 3/3 | success | done |
| ripgrep-m01-parse_binary_size | 2/3 | success | done |
| serde-m04-common_char_prefix | 2/3 | success | done |

DeepSeek final-run successes on these 10: 28/30; GPT-6 subset: 6/10 strict, 10/10 taskVerify.
