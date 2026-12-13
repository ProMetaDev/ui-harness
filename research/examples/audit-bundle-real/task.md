在 lib/utils.js 文件末尾实现一个仓库内辅助函数，不要新建文件，不要修改测试、配置或其他现有代码，不要联网或安装依赖。
签名：function uiRcJoinUrlPath(base, path)
行为：去掉 base 末尾连续 / 和 path 开头连续 /，用单个 / 连接；任一侧为空时返回另一侧处理后结果；两者都空返回 ""；只接受字符串。
在实现前后原样保留以下两行标记（标记内 task id 不得改写）：
// UI_RC_BENCH:axios-m01-JoinUrlPath:START
// UI_RC_BENCH:axios-m01-JoinUrlPath:END
可以使用语言标准库；不得为验证而改动或伪造测试。完成后用中文说明实现、边界处理和验证方式，至少 80 字。