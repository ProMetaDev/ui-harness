//! Provider 注册表：把「用哪个模型」从硬编码变成一份可切换的配置。
//!
//! 设计取舍：适配器仍然是**外部进程**（`std::process`），内核只负责选谁、
//! 传什么模型名、把选择记进日志。这样加一个 provider 不需要改 Rust 代码，
//! 也不需要把 API key 交给内核。

use std::path::{Path, PathBuf};

use ui_core::json::{self, Json};

pub struct Provider {
    pub name: String,
    /// 启动适配器的命令（argv）
    pub cmd: Vec<String>,
    /// 传给适配器的模型名（UI_MODEL）
    pub model: String,
    /// 可选的键值环境（例如 base_url）
    pub env: Vec<(String, String)>,
}

pub struct Registry {
    pub default: String,
    pub providers: Vec<Provider>,
}

impl Registry {
    pub fn load(path: &Path) -> Result<Registry, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("读不到 provider 配置 {}: {}", path.display(), e))?;
        let doc = json::parse(&text).map_err(|e| format!("provider 配置不是 JSON: {}", e))?;
        let default = doc.str_at("default").unwrap_or("").to_string();
        let mut providers = Vec::new();
        if let Some(map) = doc.get("providers").and_then(|v| match v {
            Json::Obj(items) => Some(items.clone()),
            _ => None,
        }) {
            for (name, spec) in map {
                // cmd 允许两种写法：字符串（整条 shell 命令）或 argv 数组
                let cmd: Vec<String> = match spec.get("cmd") {
                    Some(Json::Str(s)) => s.split_whitespace().map(str::to_string).collect(),
                    _ => spec
                        .arr_at("cmd")
                        .cloned()
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect(),
                };
                if cmd.is_empty() {
                    return Err(format!("provider {} 没有 cmd", name));
                }
                // 旧版 setup（Windows）曾把 canonicalize 的 `\\?\D:\...` 写进 cmd；
                // 读配置时顺手规范化，避免用户必须手工编辑 JSON。
                let cmd: Vec<String> = cmd
                    .into_iter()
                    .map(|arg| plain_path(Path::new(&arg)).to_string_lossy().to_string())
                    .collect();
                let model = spec.str_at("model").unwrap_or("").to_string();
                let mut env = Vec::new();
                if let Some(Json::Obj(items)) = spec.get("env").cloned() {
                    for (k, v) in items {
                        if let Some(s) = v.as_str() {
                            env.push((k, s.to_string()));
                        }
                    }
                }
                providers.push(Provider { name, cmd, model, env });
            }
        }
        if providers.is_empty() {
            return Err("provider 配置里没有 providers".to_string());
        }
        providers.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Registry { default, providers })
    }

    pub fn get(&self, name: &str) -> Option<&Provider> {
        self.providers.iter().find(|p| p.name == name)
    }

    /// 没指定就取 default；default 也没配就取第一个。
    pub fn pick(&self, want: Option<&str>) -> Option<&Provider> {
        match want {
            Some(n) => self.get(n),
            None => {
                if self.default.is_empty() {
                    self.providers.first()
                } else {
                    self.get(&self.default).or_else(|| self.providers.first())
                }
            }
        }
    }
}

/// 用结构化 argv/env 构造模型进程。env 不进入 Unix 命令行，Windows 也不解析
/// POSIX `VAR=val command` 前缀；这条入口供 main.rs 和 server.rs 共用。
pub fn model_for(
    provider: &Provider,
) -> Result<Box<dyn ui_core::model::Model + Send>, String> {
    if provider.cmd.is_empty() {
        return Err(format!("provider {} 的 cmd 为空", provider.name));
    }
    let mut env = provider.env.clone();
    if !provider.model.is_empty() {
        env.push(("UI_MODEL".to_string(), provider.model.clone()));
    }
    Ok(Box::new(ui_core::model::ExternalModel::new_structured(
        &provider.name,
        provider.cmd.clone(),
        env,
    )))
}

/// 默认配置在用户主目录，而不是工作区：克隆仓库不能自带可执行 provider。
/// 显式 `--providers FILE` 仍可覆盖；`ui setup` 也写这里。
pub fn default_path(_workspace: &Path) -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".ui")
        .join("providers.json")
}

/// Windows `canonicalize` 会返回 `\\?\D:\...` 的 verbatim 前缀；Node（尤其
/// Node 24）把它当普通字符串做 realpathSync 时会报 EISDIR。给外部进程的
/// 路径必须剥掉该前缀；UNC 则还原成 `\\server\share\...`。
pub fn plain_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{}", rest));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_paths_do_not_keep_windows_verbatim_prefix() {
        let drive = plain_path(Path::new(r"\\?\D:\ui\tools\chat_compat.mjs"));
        assert_eq!(drive, PathBuf::from(r"D:\ui\tools\chat_compat.mjs"));
        let unc = plain_path(Path::new(r"\\?\UNC\server\share\ui.mjs"));
        assert_eq!(unc, PathBuf::from(r"\\server\share\ui.mjs"));
        let normal = Path::new("D:/ui/tools/chat_compat.mjs");
        assert_eq!(plain_path(normal), normal);
    }
}
