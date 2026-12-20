use super::*;
use std::io::Write;

/// SSE：先补历史，再持续推送。页面刷新后能把聊天恢复出来。
pub(super) fn sse(stream: &mut TcpStream, hub: Arc<Hub>, query: &str) -> std::io::Result<()> {
    // 断线重连：`?since=<seq>` 只补之后的事件，避免整页历史再来一遍
    let since: u64 = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("since="))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
    )?;
    let (backlog, rx) = hub.subscribe(since);
    // since 早于当前保留窗口时，先明确告诉客户端“前面已经丢了”，
    // 不要让页面以为这就是完整历史。
    let min_seq = hub.min_seq();
    if min_seq > 0 && since + 1 < min_seq {
        let notice = Json::obj(vec![
            ("type", Json::from("events-dropped")),
            ("from", Json::from(since + 1)),
            ("to", Json::from(min_seq - 1)),
            ("minSeq", Json::from(min_seq)),
        ]);
        if write!(stream, "data: {}\n\n", notice.to_compact()).is_err() {
            return Ok(());
        }
    }
    for line in backlog {
        if write!(stream, "data: {}\n\n", line).is_err() {
            return Ok(());
        }
    }
    stream.flush()?;
    // 明确的订阅就绪注释：调用方可在此之后产生事件，区分实时推送与 backlog。
    if write!(stream, ": ready\n\n").is_err() {
        return Ok(());
    }
    stream.flush()?;

    loop {
        match rx.recv_timeout(std::time::Duration::from_secs(15)) {
            Ok(line) => {
                if write!(stream, "data: {}\n\n", line).is_err() {
                    break;
                }
                if stream.flush().is_err() {
                    break;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // 心跳：让浏览器知道连接还活着
                if write!(stream, ": ping\n\n").is_err() || stream.flush().is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    Ok(())
}
