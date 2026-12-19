use super::*;
use super::http::json_response_status;

/// 没有 token：不给页面、不给数据，也不泄露任何工作区信息。
/// 浏览器跨源写请求防护。
///
/// 没有 Origin / Sec-Fetch-Site 的请求（curl、本地脚本）保持兼容；浏览器发起
/// 的 fetch/表单一定会带其中一个，跨源值会被拒绝。
pub(super) fn same_origin_request(headers: &std::collections::HashMap<String, String>) -> bool {
    if let Some(site) = headers.get("sec-fetch-site") {
        return matches!(site.as_str(), "same-origin" | "none");
    }
    let origin = match headers.get("origin") {
        Some(o) => o,
        None => return true,
    };
    let host = match headers.get("host") {
        Some(h) => h,
        None => return false,
    };
    origin == &format!("http://{}", host) || origin == &format!("https://{}", host)
}

/// 账号在 `.ui/users.json` 里 `disabled: true`：403，而不是 401。
///
/// 401 会让代理层以为"token 无效"去重新登录；403 才表达"人是对的，但被停用"。
pub(super) fn disabled_account(stream: &mut TcpStream, api: bool) -> std::io::Result<()> {
    if api {
        let body = Json::obj(vec![
            ("ok", Json::Bool(false)),
            (
                "error",
                Json::from("账号已禁用（.ui/users.json disabled=true），拒绝访问"),
            ),
        ])
        .to_compact();
        return json_response_status(stream, "403 Forbidden", &body);
    }
    let body = "<!doctype html><meta charset=utf-8><title>账号已禁用</title>\
         <body style=\"font:14px/1.7 system-ui;padding:12vh 10vw;color:#333\">\
         <h1 style=\"font-size:18px\">账号已禁用</h1>\
         <p>管理员在 <code>.ui/users.json</code> 里把该账号标记为 <code>disabled: true</code>。</p>\
         </body>";
    let head = format!(
        "HTTP/1.1 403 Forbidden\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())
}

pub(super) fn unauthorized(stream: &mut TcpStream, api: bool) -> std::io::Result<()> {
    if api {
        let body = "{\"error\":\"unauthorized\"}";
        let head = format!(
            "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes())?;
        return stream.write_all(body.as_bytes());
    }
    let body = "<!doctype html><meta charset=utf-8><title>需要 token</title>\
         <body style=\"font:14px/1.7 system-ui;padding:12vh 10vw;color:#333\">\
         <h1 style=\"font-size:18px\">需要访问 token</h1>\
         <p>启动 <code>ui serve</code> 时终端会打印带 token 的地址，用它打开一次即可（之后走 Cookie）。</p>\
         </body>";
    let head = format!(
        "HTTP/1.1 401 Unauthorized\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())
}

/// 令牌：16 字节系统密码学随机源的十六进制（128 位）。
///
/// 旧实现用「时间纳秒 + pid」做 sha256：这些量本机其它程序都能猜到或枚举，
/// 猜到 token 就等于鉴权形同虚设。随机源失败时**硬失败**（返回 Err，让 serve
/// 直接退出），绝不退回时间戳派生——那会把「安全失败」变成「静默降级」。
pub(super) fn make_token() -> Result<String, String> {
    make_token_with(fill_random)
}

pub(super) fn make_token_with(
    mut fill: impl FnMut(&mut [u8]) -> Result<(), String>,
) -> Result<String, String> {
    let mut bytes = [0u8; 16];
    fill(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{:02x}", b)).collect())
}

#[cfg(unix)]
pub(super) fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    fill_random_from(std::path::Path::new("/dev/urandom"), buf)
}

#[cfg(unix)]
pub(super) fn fill_random_from(path: &std::path::Path, buf: &mut [u8]) -> Result<(), String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("打开随机源失败: {}", e))?;
    f.read_exact(buf)
        .map_err(|e| format!("读取随机源失败: {}", e))
}

#[cfg(windows)]
pub(super) fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    // BCryptGenRandom(NULL, buf, len, BCRYPT_USE_SYSTEM_PREFERRED_RNG)：
    // 系统首选 CSPRNG，零依赖（bcrypt.dll 是 Windows 自带组件）。返回 0 才算成功。
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(
            algorithm: *mut core::ffi::c_void,
            buffer: *mut u8,
            len: u32,
            flags: u32,
        ) -> i32;
    }
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    let len = u32::try_from(buf.len()).map_err(|_| "随机数长度超限".to_string())?;
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buf.as_mut_ptr(),
            len,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(format!("BCryptGenRandom 失败: 0x{:08x}", status))
    }
}

#[cfg(not(any(unix, windows)))]
pub(super) fn fill_random(_buf: &mut [u8]) -> Result<(), String> {
    Err("当前平台没有可用的系统随机源".to_string())
}

/// 会话名 → 日志文件。default 保持老路径（历史日志继续可读）。
pub(super) fn valid_session(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && ui_core::secrets::find(name).is_empty()
}
