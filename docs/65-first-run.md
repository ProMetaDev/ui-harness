# 65 · 首次使用

## 三步开始

先解压发布包，在**解压目录**执行：

```bash
# Linux
./ui setup
./ui serve --workspace /path/to/your-project --port 7788

# Windows PowerShell
.\ui.exe setup
.\ui.exe serve --workspace D:\code\your-project --port 7788
```

`ui setup` 会写用户主目录，而不是工作区：

```text
Linux:   ~/.ui/providers.json
Windows: %USERPROFILE%\.ui\providers.json
```

之后 `ui serve` 会自动使用默认 provider，不需要再记 `UI_MODEL_CMD`。
不要把可执行配置放进工作区；显式 `--providers FILE` 仍可覆盖默认路径。

## setup 会问什么

```text
provider 名称
base_url（OpenAI 兼容，填到 /v1 即可，不要填完整 /v1/chat/completions）
model
api_key
适配器脚本
```

生成的配置：

```json
{
  "default": "openai",
  "providers": {
    "openai": {
      "cmd": ["node", "tools/chat_compat.mjs"],
      "model": "your-model",
      "env": {
        "UI_CHAT_BASE": "https://api.openai.com/v1",
        "UI_CHAT_KEY": "sk-..."
      }
    }
  }
}
```

文件权限在 Unix 上设为 `0600`。

## 适配器要求

当前 provider 通过 `chat_compat.mjs` 适配 OpenAI 兼容端点，需要本机有 Node.js 18+：

```bash
node -v
```

源码包和发布包都自带 `tools/chat_compat.mjs`；从解压目录启动时，
`cmd` 里的 `node tools/chat_compat.mjs` 会相对当前目录解析。
如果从其他目录启动，请在 setup 时把适配器路径写成绝对路径。

## 检查配置

```bash
ui providers --workspace .
```

## 启动

```bash
ui serve --workspace /path/to/your-project --port 7788
```

如果是从解压目录启动，`ui`/`ui.exe` 使用解压目录里的可执行文件，测试项目用
`--workspace` 绝对路径指定；第一次打开终端打印的带 token 地址：

```text
http://127.0.0.1:7788/?t=<一次性 token>
```

浏览器打开后才会写入登录 Cookie。

## 注意

- `api_key` 输入会回显，不要在截图/录屏中暴露；
- 不要提交用户主目录的 `.ui/providers.json`；
- 仓库里的 `.gitignore` 应覆盖 `.ui/`；
- 如果已有配置，`ui setup` 会询问是否覆盖；`--force` 可直接覆盖。
