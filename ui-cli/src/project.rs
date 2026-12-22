//! 项目选择器：启动另一个 workspace 的 ui serve 子进程。
//!
//! 这里集中放 token 传递、项目根目录限制和子进程生命周期；HTTP 路由只负责
//! 解析请求和回包，避免把安全策略继续混在 server.rs 里。

use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::Mutex;

pub fn open_project_url(
    raw_path: &str,
    token: &str,
    trusted_proxy: bool,
    project_root: Option<&std::path::Path>,
    children: &Mutex<Vec<std::process::Child>>,
) -> Result<String, String> {
    if trusted_proxy {
        return Err("受信代理模式默认禁用项目选择器；项目选择器只允许本机单用户使用".to_string());
    }
    let raw = raw_path.trim();
    if raw.is_empty() {
        return Err("项目路径不能为空".to_string());
    }
    let path = std::fs::canonicalize(raw)
        .map_err(|e| format!("项目路径不可访问: {} ({})", raw, e))?;
    if !path.is_dir() {
        return Err(format!("不是目录: {}", path.display()));
    }
    if let Some(root) = project_root {
        let root = std::fs::canonicalize(root)
            .map_err(|e| format!("项目根目录不可访问: {} ({})", root.display(), e))?;
        if !path.starts_with(&root) {
            return Err(format!("项目不在允许的根目录内: {}", root.display()));
        }
    }
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("找不到可用端口: {}", e))?;
        listener
            .local_addr()
            .map_err(|e| format!("读取端口失败: {}", e))?
            .port()
    };
    let cwd = std::env::current_dir().map_err(|e| format!("读取当前目录失败: {}", e))?;
    let mut child_args: Vec<std::ffi::OsString> = Vec::new();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let s = arg.to_string_lossy().to_string();
        if matches!(
            s.as_str(),
            "--workspace" | "--port" | "--session" | "--journal" | "--project-root" | "--token"
        ) {
            let _ = args.next();
            continue;
        }
        if s.starts_with("--workspace=")
            || s.starts_with("--port=")
            || s.starts_with("--session=")
            || s.starts_with("--journal=")
            || s.starts_with("--project-root=")
            || s.starts_with("--token=")
        {
            continue;
        }
        // 显式 --providers 才能跨目录沿用；默认配置从用户主目录读取。
        if s == "--providers" {
            if let Some(value) = args.next() {
                let mut file = std::path::PathBuf::from(&value);
                if file.is_relative() {
                    file = cwd.join(file);
                }
                child_args.push("--providers".into());
                child_args.push(file.into_os_string());
            }
            continue;
        }
        if let Some(value) = s.strip_prefix("--providers=") {
            let mut file = std::path::PathBuf::from(value);
            if file.is_relative() {
                file = cwd.join(file);
            }
            child_args.push("--providers".into());
            child_args.push(file.into_os_string());
            continue;
        }
        let path_options = ["--private", "--policy", "--plugins", "--mcp"];
        let mut handled_path = false;
        for option in path_options {
            if s == option {
                if let Some(value) = args.next() {
                    let mut path = std::path::PathBuf::from(&value);
                    if path.is_relative() {
                        path = cwd.join(path);
                    }
                    child_args.push(option.into());
                    child_args.push(path.into_os_string());
                }
                handled_path = true;
                break;
            }
            if let Some(value) = s.strip_prefix(&format!("{}=", option)) {
                let mut path = std::path::PathBuf::from(value);
                if path.is_relative() {
                    path = cwd.join(path);
                }
                child_args.push(option.into());
                child_args.push(path.into_os_string());
                handled_path = true;
                break;
            }
        }
        if handled_path {
            continue;
        }
        if s == "--mock" {
            if let Some(value) = args.next() {
                let mut mock = std::path::PathBuf::from(&value);
                if mock.is_relative() {
                    mock = cwd.join(mock);
                }
                child_args.push("--mock".into());
                child_args.push(mock.into_os_string());
            }
            continue;
        }
        child_args.push(arg);
    }
    child_args.push("--workspace".into());
    child_args.push(path.clone().into_os_string());
    child_args.push("--port".into());
    child_args.push(port.to_string().into());
    if token.is_empty() {
        // 保持父服务 `--token off` 的本地无鉴权语义；环境变量只能传非空 token。
        child_args.push("--token".into());
        child_args.push("off".into());
    }
    if let Some(root) = project_root {
        let root = std::fs::canonicalize(root)
            .map_err(|e| format!("项目根目录不可访问: {} ({})", root.display(), e))?;
        child_args.push("--project-root".into());
        child_args.push(root.into_os_string());
    }
    let exe = std::env::current_exe().map_err(|e| format!("找不到 ui 可执行文件: {}", e))?;
    let mut kids = children.lock().unwrap();
    kids.retain_mut(|child| match child.try_wait() {
        Ok(None) => true,
        _ => false,
    });
    if kids.len() >= 4 {
        return Err("已打开的项目过多（上限 4 个），请先关闭一些项目服务".to_string());
    }
    let mut child = Command::new(exe)
        .args(&child_args)
        .current_dir(&path)
        .env("UI_SERVE_TOKEN", token)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("启动项目服务失败: {}", e))?;
    let mut ready = false;
    for _ in 0..60 {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            ready = true;
            break;
        }
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    if !ready {
        let _ = child.kill();
        let _ = child.wait();
        return Err("项目服务未能在 3 秒内启动".to_string());
    }
    kids.push(child);
    Ok(format!("http://127.0.0.1:{}/app", port))
}
