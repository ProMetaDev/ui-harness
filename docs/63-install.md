# 63 · 安装与升级

## 直接下载（推荐）

发布包：

```text
ui-<version>-linux-x86_64.tar.gz
SHA256SUMS
```

```bash
sha256sum -c SHA256SUMS
tar -xzf ui-<version>-linux-x86_64.tar.gz
cd ui-<version>-linux-x86_64
./ui --version
./ui doctor
```

## 从源码构建

需要 Rust stable：

```bash
git clone https://github.com/ProMetaDev/ui-harness.git
cd ui-harness
cargo build --release -p ui-cli
./target/release/ui --version
```

## 打 Linux 包

维护者：

```bash
bash tools/package.sh
```

生成：

```text
dist/ui-<version>-linux-x86_64.tar.gz
dist/SHA256SUMS
```

## 升级

```bash
# 备份当前工作区
cp -a your-workspace your-workspace.bak
# 下载新版本，校验，替换 ui
./ui doctor
./ui verify --workspace your-workspace
```

## 平台

- Linux x86_64：已有发布包；
- Windows x86_64：CI 构建 `ui.exe`，发布包后续补；
- macOS：从源码构建。

## 不做的事

- 不提供 `curl | sh` 的静默安装；
- 不自动修改 PATH；
- 不自动迁移 `.ui/` 数据。
