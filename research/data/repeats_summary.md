# Repeat study: 5 flipped tasks × 3 runs

固定：

```text
binary: ui 0.4.0 (sha256 dc32e22a...)
tasks:  out/bench/tasks-final
provider: DeepSeek
```

结果：

| task | runs | success | taskVerify | notes |
|---|---:|---:|---:|---|
| express-m04-ParseTrustProxy | 3 | 2/3 | 2/3 | 1 次代码失败 |
| requests-m01-unquote_header_filename | 3 | 2/3 | 2/3 | 1 次代码失败 |
| ripgrep-m01-parse_binary_size | 3 | 3/3 | 3/3 | 任务级预算后稳定 |
| serde-m02-json_escape | 3 | 1/3 | 3/3 | 2 次 budget；代码检查通过 |
| serde-m04-common_char_prefix | 3 | 3/3 | 3/3 | 任务级预算后稳定 |
| **total** | **15** | **11/15** | **13/15** | |

## 失败分型

- express-m04 run3：`done`，taskVerify=1，code failure；
- requests-m01 run3：`done`，taskVerify=1，code failure；
- serde-m02 run2：`step_budget`，40 calls，326,969 tokens；
- serde-m02 run3：`budget`，204,783 tokens，额外文件。

## 解释

1. **不是所有翻转都是随机**：
   - ripgrep-m01 和 serde-m04 在任务级预算后 3/3 稳定；
   - serde-m02 仍受预算/额外文件影响；
   - express/requests 有真实的 1/3 代码失败波动。
2. **单次 40/40 不能外推为稳定 100%**：
   同一批任务重复 3 次，5 个翻转任务合计只有 11/15 strict success。
3. **taskVerify 与 status 分离很重要**：
   serde-m02 三次 taskVerify 都通过，但 2 次因预算被判 failed；
   如果只看 status，会误判为代码能力问题。

## 对论文的结论

- 稳定任务：35/40；
- 翻转任务：5/40，重复 15 次后 11/15 success；
- 翻转主要来自代码波动（2 个任务）和预算（1 个任务）；
- 审计/预算/额外文件必须单独报告。
