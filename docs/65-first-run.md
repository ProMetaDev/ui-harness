# 65 · 首次使用

## 三步开始

```bash
cd your-project
ui setup --workspace .
ui serve --workspace .
```

`ui setup` 会写：

```text
your-project/.ui/providers.json
```

之后 `ui serve` 会自动使用默认 provider，不需要再记 `UI_MODEL_CMD`。

## setup 会问什么

```text
provider 名称
base_url（OpenAI 兼容，通常以 /v1 结尾）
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

当前 provider 通过 `chat_compat.mjs` 适配 OpenAI 兼容端点，需要本机有：

```text
node
tools/chat_compat.mjs
```

源码包和发布包都自带 `tools/chat_compat.mjs`；需要本机有 Node。  
如果 `ui` 不在仓库根目录启动，请在 setup 时把适配器路径写成绝对路径。

## 检查配置

```bash
ui providers --workspace .
```

## 启动

```bash
ui serve --workspace . --port 7788
```

浏览器打开终端打印的地址。

## 注意

- `api_key` 输入会回显；
- 不要提交 `.ui/providers.json`；
- 仓库里的 `.gitignore` 应覆盖 `.ui/`；
- 如果已有配置，`ui setup` 会询问是否覆盖；`--force` 可直接覆盖。
