use super::*;

/// `/snapshot` 的完整页面：把事件日志与启动信息注入静态 HTML。
pub(super) fn snapshot_page(hub: &Hub, limit: Option<usize>) -> String {
    let current = hub_lock(&hub.session).clone();
    let mut lines: Vec<String> = hub_lock(&hub.log)
        .iter()
        .filter(|(_, line)| {
            // 旧日志/测试事件没有 session 字段：保留，避免把兼容格式全过滤掉。
            match ui_core::json::parse(line) {
                Ok(event) => event
                    .str_at("session")
                    .map(|s| s == current)
                    .unwrap_or(true),
                Err(_) => true,
            }
        })
        .map(|(_, line)| line.clone())
        .collect();
    if let Some(limit) = limit {
        let start = lines.len().saturating_sub(limit.min(5_000));
        lines.drain(0..start);
    }
    let boot = lines.join(",");
    let mut ready = hub.ready.lock().unwrap().clone().unwrap_or(Json::Null);
    ui_core::secrets::redact_json(&mut ready);
    let inject = format!(
        "<script>window.__UI_BOOT__=[{}];window.__UI_BUSY__={};window.__UI_READY__={};</script>\n</head>",
        script_safe_json(&boot),
        hub.busy.load(Ordering::SeqCst),
        script_safe_json(&ready.to_compact())
    );
    CHAT_HTML.replace("</head>", &inject)
}

pub(super) fn html(stream: &mut TcpStream, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

pub(super) fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("");
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
                out.push(b[i]);
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

pub(super) fn image(stream: &mut TcpStream, body: &[u8], mime: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: public, max-age=86400\r\nConnection: close\r\n\r\n",
        mime,
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// 应用脚本/样式不做长缓存：开发时改一行 CSS/JS 必须刷新就生效，
/// 也避免页面和服务端二进制版本错位。
pub(super) fn asset(stream: &mut TcpStream, body: &[u8], mime: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        mime,
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// 目录列表的错误形状保持 `{"entries":[],"error":...}`：页面只读 `entries`，
/// 旧版本也返回同样的键，避免前端因为字段缺失而报错。
pub(super) fn tree_error(stream: &mut TcpStream, message: &str) -> std::io::Result<()> {
    let out = Json::obj(vec![
        ("path", Json::from("")),
        ("entries", Json::Arr(Vec::new())),
        ("error", Json::from(message)),
    ]);
    json_response(stream, &out.to_compact())
}

pub(super) fn file_error(stream: &mut TcpStream, message: &str) -> std::io::Result<()> {
    let out = Json::obj(vec![
        ("ok", Json::Bool(false)),
        ("error", Json::from(message)),
    ]);
    json_response(stream, &out.to_compact())
}

/// 敏感文件的预览拒绝：正文形状与 `file_error` 一致（页面仍读 `ok/error`），
/// HTTP 状态换成 403——「存在但不给看」要和「路径不存在」分开。
pub(super) fn file_forbidden(stream: &mut TcpStream, message: &str) -> std::io::Result<()> {
    let out = Json::obj(vec![
        ("ok", Json::Bool(false)),
        ("error", Json::from(message)),
    ]);
    json_response_status(stream, "403 Forbidden", &out.to_compact())
}

pub(super) fn json_response(stream: &mut TcpStream, body: &str) -> std::io::Result<()> {
    json_response_status(stream, "200 OK", body)
}

pub(super) fn text_response(stream: &mut TcpStream, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; version=0.0.4; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

pub(super) fn metrics_text(hub: &Hub) -> String {
    let active = hub_lock(&hub.active).is_some() as u64;
    let queued = hub_lock(&hub.queue).len() as u64;
    let tools = hub_lock(&hub.tools).len() as u64;
    let pending = hub_lock(&hub.approval).is_some() as u64;
    let events = hub_lock(&hub.log).len() as u64;
    let seq = hub.seq.load(Ordering::SeqCst);
    let uptime = ui_core::time::now_ms().saturating_sub(hub.epoch) / 1000;
    format!(
        "# HELP ui_up 1 if the process is serving\n\
         # TYPE ui_up gauge\n\
         ui_up 1\n\
         # HELP ui_uptime_seconds process uptime\n\
         # TYPE ui_uptime_seconds gauge\n\
         ui_uptime_seconds {}\n\
         # HELP ui_events_seq last broadcast sequence\n\
         # TYPE ui_events_seq counter\n\
         ui_events_seq {}\n\
         # HELP ui_events_in_memory events retained in memory\n\
         # TYPE ui_events_in_memory gauge\n\
         ui_events_in_memory {}\n\
         # HELP ui_tasks_active currently running web tasks\n\
         # TYPE ui_tasks_active gauge\n\
         ui_tasks_active {}\n\
         # HELP ui_tasks_queued queued web tasks\n\
         # TYPE ui_tasks_queued gauge\n\
         ui_tasks_queued {}\n\
         # HELP ui_tools_stored cached full tool outputs\n\
         # TYPE ui_tools_stored gauge\n\
         ui_tools_stored {}\n\
         # HELP ui_approval_pending pending approval\n\
         # TYPE ui_approval_pending gauge\n\
         ui_approval_pending {}\n",
        uptime, seq, events, active, queued, tools, pending
    )
}

pub(super) fn json_response_status(stream: &mut TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status,
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}
