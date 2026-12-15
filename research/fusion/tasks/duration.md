请在 lib/format.js 中实现并导出 `parseDuration(ms)`，并在 test/format.test.js 中为它添加测试。不要修改其他代码。

行为要求：

- `ms` 必须是非负整数；否则抛出 `TypeError`；
- `0` 到 `999` 返回 `"<n> ms"`；
- `1000` 及以上返回秒，保留一位小数，例如 `1000 -> "1.0 s"`、`1500 -> "1.5 s"`、`60000 -> "60.0 s"`；
- 只接受数字，不接受字符串。

同时：

- 在 README.md 末尾添加 `## Formatting` 段落，说明 `parseDuration` 的用途和用法；
- 在 docs/quickstart.md 末尾添加 `## Formatting` 段落，给出一个 Node 调用示例；
- 只改这四个文件：`lib/format.js`、`test/format.test.js`、`README.md`、`docs/quickstart.md`（测试文件可以新建）；
- 完成后运行 `npm test`，并确保通过。
