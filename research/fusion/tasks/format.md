请在 lib/format.js 中实现并导出 `formatBytes(bytes)`，并在 test/format.test.js 中为它添加测试。不要修改其他代码。

行为要求：

- `bytes` 必须是非负整数；否则抛出 `TypeError`；
- `0` 到 `1023` 返回 `"<n> B"`；
- 以后按 1024 进位，返回一位小数的 `"<n.n> KB"` / `"<n.n> MB"` / `"<n.n> GB"`；
- 例如 `1024 -> "1.0 KB"`，`1536 -> "1.5 KB"`。

同时：

- 在 README.md 末尾添加 `## Formatting` 段落，说明 `formatBytes` 的用途和用法；
- 在 docs/quickstart.md 末尾添加 `## Formatting` 段落，给出一个 Node 调用示例；
- 只改这四个文件：`lib/format.js`、`test/format.test.js`、`README.md`、`docs/quickstart.md`（测试文件可以新建）；
- 完成后运行 `npm test`，并确保通过。
