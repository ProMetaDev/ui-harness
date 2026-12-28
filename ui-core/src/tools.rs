//! The tool surface: small, explicit, honest about effects.
//!
//! Each tool declares (a) the effects a *specific* call will have, (b) whether
//! repeating it after a crash is safe, (c) the parameters the prompt renders.
//! There is no capability "mode": effects are computed from the arguments.

use crate::json::Json;
use crate::policy::{Effect, FS_READ, FS_WRITE, PROC_EXEC, READ_PRIVATE};
use crate::protected::{
    is_allowed_read, is_private_dir_name, is_private_path, is_private_real_path,
    is_sensitive_or_private, is_sensitive_read_path, private_dir_names, private_entries,
};
use crate::skill::Catalog;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const MAX_OUTPUT_BYTES: usize = 16_000;
/// 单条子进程输出在**读取阶段**的硬上限。不能等 read_to_string 读完再 cap：
/// `yes` / `cat /dev/zero` 会先把这个进程撑爆。8 MiB 足够容纳正常构建日志，
/// 超出部分明确标记并丢弃。
pub const MAX_CHILD_CAPTURE: u64 = 8 * 1024 * 1024;

fn read_capped<R: Read>(reader: R, max: u64) -> String {
    let mut buf = Vec::new();
    let mut limited = reader.take(max + 1);
    let _ = limited.read_to_end(&mut buf);
    let truncated = buf.len() as u64 > max;
    if truncated {
        buf.truncate(max as usize);
    }
    let mut s = String::from_utf8_lossy(&buf).to_string();
    if truncated {
        s.push_str(&format!("\n…[输出超过 {} MiB，已截断]", max / 1024 / 1024));
    }
    s
}

pub struct Ctx {
    pub workspace: PathBuf,
    /// 取消令牌：让长时间运行的工具（shell）能被 Ctrl-C 打断
    pub cancel: crate::cancel::Cancel,
    /// 外部 MCP 工具（没配置就是 None，`mcp_call` 会明确报错）
    pub mcp: Option<std::sync::Arc<std::sync::Mutex<crate::mcp::Hub>>>,
    /// 子进程环境卫生：默认把名字看起来像密钥的环境变量从 shell 子进程里剔掉
    pub env_scrub: bool,
    /// 插件集（提供 plugin_call 能调的工具；None 表示没装）
    pub plugins: Option<std::sync::Arc<crate::plugin::Set>>,
    /// 观测式效果：shell/插件/MCP 执行前后扫工作区，把实际改动记进日志
    pub env_observe: bool,
    /// OS 沙箱（Linux Landlock）：把 shell 的写入限制在工作区
    pub sandbox: crate::sandbox::Config,
}

impl Default for Ctx {
    fn default() -> Self {
        Ctx {
            workspace: PathBuf::new(),
            cancel: crate::cancel::Cancel::new(),
            mcp: None,
            env_scrub: true,
            plugins: None,
            env_observe: true,
            sandbox: crate::sandbox::Config::default(),
        }
    }
}

impl Ctx {
    pub fn resolve(&self, p: &str) -> PathBuf {
        let path = Path::new(p);
        let joined = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.workspace.join(path)
        };
        // 在进入策略层之前折掉 `.`/`..`：否则 `<ws>/../etc/passwd` 仍然以
        // `<ws>/` 开头，`<ws>/**` 的 glob（`**` 跨分隔符）会把它当工作区内放行。
        lexical_normalize(&joined)
    }
}

/// 纯词法规范化，不碰文件系统，所以对尚不存在的写入目标也成立。
///
/// 相对路径一路 `..` 到根之上时保留 `..`，绝不悄悄变成「当前目录」——
/// 否则另一种形态的越界路径会重新匹配上工作区规则。
pub(crate) fn lexical_normalize(path: &Path) -> PathBuf {
    use std::path::Component;
    // 相对路径没有 `..` 就不动：库调用方可以传 `demo` 或 `.`，这时折掉
    // `./` 会让按 workspace 拼出来的策略 pattern（`./**`）匹配不上。
    //
    // 绝对路径（CLI 的 workspace 总是 canonicalize 过的）则一律规范化：
    // `<ws>/./secrets` 和 `<ws>/secrets` 是同一个目录，策略层按字面匹配，
    // 不折掉 `.`/尾斜杠就等于给 Deny 规则留了一条后缀绕过。
    if !path.is_absolute() && !path.components().any(|c| matches!(c, Component::ParentDir)) {
        return path.to_path_buf();
    }
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !out.has_root() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct ToolResult {
    pub ok: bool,
    pub content: String,
    pub error: Option<String>,
    pub meta: Json,
}

impl ToolResult {
    pub fn ok(content: impl Into<String>) -> ToolResult {
        ToolResult {
            ok: true,
            content: content.into(),
            error: None,
            meta: Json::Obj(vec![]),
        }
    }

    pub fn err(message: impl Into<String>) -> ToolResult {
        let m = message.into();
        ToolResult {
            ok: false,
            content: String::new(),
            error: Some(m),
            meta: Json::Obj(vec![]),
        }
    }

    /// 模型、Journal 与 Web 全文共用的规范化文本。失败命令也可能先写 stdout，
    /// 再有非零退出错误；只取 error 会把现场输出永久丢掉。
    pub fn combined_text(&self) -> String {
        match &self.error {
            Some(e) if self.content.trim().is_empty() => e.clone(),
            Some(e) => format!("{}\n\n[错误] {}", self.content, e),
            None => self.content.clone(),
        }
    }
}

#[derive(Clone)]
pub struct Tool {
    pub name: &'static str,
    pub summary: &'static str,
    pub idempotent: bool,
    pub params: &'static [(&'static str, &'static str, bool)],
    pub effects: fn(&Json, &Ctx) -> Vec<Effect>,
    pub run: fn(&Json, &Ctx) -> ToolResult,
}

fn cap(text: &str) -> String {
    if text.len() <= MAX_OUTPUT_BYTES {
        return text.to_string();
    }
    let mut end = MAX_OUTPUT_BYTES;
    while !text.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    format!(
        "{}\n… [已截断到 {} 字节，用 offset/limit 继续读]",
        &text[..end],
        MAX_OUTPUT_BYTES
    )
}

fn arg_str(args: &Json, key: &str) -> Result<String, String> {
    args.str_at(key)
        .map(str::to_string)
        .ok_or_else(|| format!("缺少参数 `{}` (string)", key))
}

/// 读入口的统一判定：隐私清单挡住，`.ui/tool-output/` 是唯一例外。
///
/// 例外存在的理由很具体：长工具输出会落盘到那里，上下文里只留一小片，
/// 模型必须能把全文读回来（`agent::retain_tool_output`）。日志、会话与按
/// 清单扣留的原文（`.ui/tool-private/`）不在例外里——后者的例外等于旁门。
/// 例外只认真实路径在 tool-output 里的普通文件（`is_allowed_read`）；敏感
/// 单文件（`.env*`、私钥、证书）没有例外档，名字命中就拒绝。
/// 策略层也按同一份清单生成 Deny 规则；这里补的是第二个入口——测试、工作流
/// 直调与将来的 SDK 面不经过策略层，边界不能只在策略层。
fn blocked_read(ctx: &Ctx, path: &Path) -> bool {
    is_sensitive_read_path(path)
        || ((is_private_path(&ctx.workspace, path) || is_private_real_path(&ctx.workspace, path))
            && !is_allowed_read(&ctx.workspace, path))
}

/// 写入口：没有例外，敏感名单文件同样按名字拒绝。
///
/// `is_allowed_read` 只放宽读——往截断缓存里写文件，就是往模型下一轮的
/// "原文"里塞伪造内容，它自己会被骗。`.env` / 私钥也不许通过编辑写回或改掉。
fn blocked_write(ctx: &Ctx, path: &Path) -> bool {
    is_sensitive_or_private(&ctx.workspace, path)
}

fn fs_read_effects(args: &Json, ctx: &Ctx) -> Vec<Effect> {
    let p = args.str_at("path").unwrap_or("");
    vec![Effect::new(
        FS_READ,
        ctx.resolve(p).to_string_lossy().to_string(),
    )]
}

/// 「文件不存在」在 `.ui/tool-output/` 上有第二种解释：原文被保留策略清掉了。
///
/// 两种情况要分开说。这个目录是内核自己写、自己按策略删的（`spill::prune`），
/// 上下文里那句"完整内容在 …"可能就是删之前留下的。指过去的人如果只看到
/// "不存在"，最自然的下一步是重跑那条隐私命令——刚花力气扣留的内容又被读回上下文。
fn missing_file_note(ctx: &Ctx, path: &Path, rel: &str) -> String {
    if crate::spill::dirs(&ctx.workspace)
        .iter()
        .any(|d| path.starts_with(d))
    {
        return format!(
            "落盘原文已按保留策略清理，不在了: {}（当前策略 {}；`ui spill` 查看与清理）",
            rel,
            crate::spill::Policy::from_env().describe()
        );
    }
    format!("文件不存在: {}", rel)
}

fn fs_read_run(args: &Json, ctx: &Ctx) -> ToolResult {
    let rel = match arg_str(args, "path") {
        Ok(v) => v,
        Err(e) => return ToolResult::err(e),
    };
    let p = ctx.resolve(&rel);
    // 清单判定在「文件不存在」之前：反过来的话，试一个隐私路径会得到
    // "不存在"，模型就学着相信那里真的没有东西。
    if blocked_read(ctx, &p) {
        return ToolResult::err(protected_error(&p));
    }
    let meta = match fs::metadata(&p) {
        Ok(m) => m,
        Err(_) => return ToolResult::err(missing_file_note(ctx, &p, &rel)),
    };
    if meta.is_dir() {
        return ToolResult::err(format!("这是一个目录: {}", rel));
    }
    // 整个文件读进内存：没有上限时，一个巨大的日志文件就能把进程撑爆。
    // 超过阈值就要求模型自己用 offset/limit 分页读（它本来就有这个参数）。
    const MAX_READ_BYTES: u64 = 8 * 1024 * 1024;
    if meta.len() > MAX_READ_BYTES {
        return ToolResult::err(format!(
            "文件太大（{} 字节，上限 {}）：请用 offset/limit 分页读，或用 shell 的 head/tail/grep",
            meta.len(),
            MAX_READ_BYTES
        ));
    }
    let text = match fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) => return ToolResult::err(format!("读取失败: {}", e)),
    };
    let lines: Vec<&str> = text.lines().collect();
    let offset = args.u64_at("offset").unwrap_or(1).max(1) as usize;
    let limit = args.u64_at("limit").unwrap_or(200).max(1) as usize;
    let start = (offset - 1).min(lines.len());
    // offset/limit 来自模型参数：`u64::MAX` 会让 `start + limit` 溢出（debug
    // panic，release 回绕后 `lines[start..end]` 越界 panic）。
    let end = start.saturating_add(limit).min(lines.len());
    let mut body = String::new();
    for (i, line) in lines[start..end].iter().enumerate() {
        body.push_str(&format!("{:5}  {}\n", start + i + 1, line));
    }
    if end < lines.len() {
        body.push_str(&format!("… 还有 {} 行\n", lines.len() - end));
    }
    ToolResult {
        ok: true,
        content: cap(&body),
        error: None,
        meta: Json::obj(vec![
            ("lines", Json::from(lines.len())),
            ("shown", Json::from(end - start)),
        ]),
    }
}

fn fs_write_effects(args: &Json, ctx: &Ctx) -> Vec<Effect> {
    let p = args.str_at("path").unwrap_or("");
    vec![Effect::new(
        FS_WRITE,
        ctx.resolve(p).to_string_lossy().to_string(),
    )]
}

fn fs_write_run(args: &Json, ctx: &Ctx) -> ToolResult {
    let rel = match arg_str(args, "path") {
        Ok(v) => v,
        Err(e) => return ToolResult::err(e),
    };
    let content = match arg_str(args, "content") {
        Ok(v) => v,
        Err(e) => return ToolResult::err(e),
    };
    let p = ctx.resolve(&rel);
    if blocked_write(ctx, &p) {
        return ToolResult::err(protected_error(&p));
    }
    if let Some(parent) = p.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            return ToolResult::err(format!("创建目录失败: {}", e));
        }
    }
    let tmp = p.with_extension(format!("ui-tmp-{}", std::process::id()));
    if let Err(e) = fs::write(&tmp, &content) {
        return ToolResult::err(format!("写入失败: {}", e));
    }
    if let Err(e) = fs::rename(&tmp, &p) {
        let _ = fs::remove_file(&tmp);
        return ToolResult::err(format!("落盘失败: {}", e));
    }
    ToolResult::ok(format!("写入 {} 字节到 {}", content.len(), p.display()))
}

fn fs_edit_effects(args: &Json, ctx: &Ctx) -> Vec<Effect> {
    let p = args.str_at("path").unwrap_or("");
    vec![Effect::new(
        FS_WRITE,
        ctx.resolve(p).to_string_lossy().to_string(),
    )]
}

fn fs_edit_run(args: &Json, ctx: &Ctx) -> ToolResult {
    let rel = match arg_str(args, "path") {
        Ok(v) => v,
        Err(e) => return ToolResult::err(e),
    };
    let old = match arg_str(args, "old") {
        Ok(v) => v,
        Err(e) => return ToolResult::err(e),
    };
    let new = match arg_str(args, "new") {
        Ok(v) => v,
        Err(e) => return ToolResult::err(e),
    };
    let replace_all = args.bool_at("replaceAll").unwrap_or(false);
    if old.is_empty() {
        // 空串在 Rust 的 matches() 里会匹配每一个位置（"a".matches("")==2）。
        // 让它走到下面的计数分支，模型会收到一句"原文出现 N 次"，完全读不懂。
        return ToolResult::err(
            "参数 `old` 不能为空（空串会匹配文件的每一处）；要在文件里新增内容请改用 fs_append。"
                .to_string(),
        );
    }
    let p = ctx.resolve(&rel);
    // 编辑既是读也是写，按写的那一档判：`.ui/tool-output/` 的读例外
    // 不适用于它，否则"读回全文"变成"改写全文"。
    if blocked_write(ctx, &p) {
        return ToolResult::err(protected_error(&p));
    }
    let before = match fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return ToolResult::err(format!("文件不存在: {}", rel))
        }
        Err(e) => return ToolResult::err(format!("读取文件失败: {}", e)),
    };
    let count = before.matches(&old).count();
    if count == 0 {
        // 回执必须**可操作**：正式评测里 28 个"一个字都没改"的失败任务，
        // 16 次编辑尝试 0 次成功，全靠一句"没找到要替换的原文"撑着——模型只能再猜一次。
        // 这里只给文件规模与出口，**不回显任何正文**：把文件片段抄进错误串，
        // 等于让同一份内容再走一遍 Journal 与网页出口，绕开落账前那道脱敏门。
        return ToolResult::err(format!(
            "没找到要替换的原文：{} 有 {} 行 / {} 字节，`old` 不是文件里逐字存在的片段。\
             请先 fs_read 要改的那几行再编辑；若任务是在文件里新增内容，改用 fs_append（追加到末尾）。",
            rel,
            before.lines().count(),
            before.len()
        ));
    }
    if count > 1 && !replace_all {
        // 给行号不给正文：模型要的是"这 N 处分别在哪"，不是文件副本。
        // 只取前 8 处——`old` 是 `\n` 这类高频串时，全量行号会把回执撑爆。
        let mut hits: Vec<usize> = Vec::new();
        for (pos, _) in before.match_indices(&old).take(8) {
            hits.push(before[..pos].matches('\n').count() + 1);
        }
        let mut shown = hits
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("、");
        if count > hits.len() {
            shown.push_str(&format!("…（共 {} 处）", count));
        }
        return ToolResult::err(format!(
            "原文出现 {} 次（起始行：{}）；请把 `old` 扩到唯一的上下文（连前后各一行），\
             只有确实要替换全部时才设 replaceAll: true。若任务是新增内容，改用 fs_append。",
            count, shown
        ));
    }
    let after = if replace_all {
        before.replace(&old, &new)
    } else {
        before.replacen(&old, &new, 1)
    };
    if let Err(e) = fs::write(&p, after) {
        return ToolResult::err(format!("写入失败: {}", e));
    }
    ToolResult::ok(format!("已编辑 {}（{} 处）", p.display(), count))
}

/// 追加写入。存在理由很具体：正式评测的 40 个修改任务几乎都是"在文件末尾加一段
/// 实现"（见 `docs/58-improvement-roadmap.md` §1 E9）。用 `fs_edit` 做追加必须先猜
/// 一段"末尾恰好存在的原文"，猜错就是那次 16 次编辑 0 次成功；用 `fs_write` 做追加
/// 又要求模型手里已经有**整个文件**——它没有，于是不敢用，宁可不改。
fn fs_append_effects(args: &Json, ctx: &Ctx) -> Vec<Effect> {
    let p = args.str_at("path").unwrap_or("");
    vec![Effect::new(
        FS_WRITE,
        ctx.resolve(p).to_string_lossy().to_string(),
    )]
}

fn fs_append_run(args: &Json, ctx: &Ctx) -> ToolResult {
    let rel = match arg_str(args, "path") {
        Ok(v) => v,
        Err(e) => return ToolResult::err(e),
    };
    let text = match arg_str(args, "text") {
        Ok(v) => v,
        Err(e) => return ToolResult::err(e),
    };
    if text.is_empty() {
        return ToolResult::err("参数 `text` 不能为空：空追加不改任何东西，请给出要写入的内容。");
    }
    let p = ctx.resolve(&rel);
    if blocked_write(ctx, &p) {
        return ToolResult::err(protected_error(&p));
    }
    // 只追加、不创建：路径写错时"顺手创建"会留下一个没人要的新文件，
    // 而评测的 expect 检查正是"没有多余改动"。要新建请用 fs_write。
    let mut file = match fs::OpenOptions::new().append(true).open(&p) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return ToolResult::err(format!(
                "文件不存在: {}（fs_append 只往已有文件末尾追加；要新建文件请用 fs_write）",
                rel
            ))
        }
        Err(e) => return ToolResult::err(format!("打开文件失败: {}", e)),
    };
    // 原样追加，**不补换行**：悄悄改写参数正是这项目撤过的那类"把失败当成功"。
    // 需要换行由调用方自己写进 text，回执里也如实报字节数，模型能核对。
    if let Err(e) = file.write_all(text.as_bytes()) {
        return ToolResult::err(format!("写入失败: {}", e));
    }
    if let Err(e) = file.flush() {
        return ToolResult::err(format!("写入失败: {}", e));
    }
    drop(file);
    ToolResult::ok(format!(
        "已原样追加 {} 字节到 {}（未自动补换行）",
        text.len(),
        p.display()
    ))
}

fn fs_search_effects(_args: &Json, ctx: &Ctx) -> Vec<Effect> {
    vec![Effect::new(
        FS_READ,
        ctx.workspace.to_string_lossy().to_string(),
    )]
}

fn fs_search_run(args: &Json, ctx: &Ctx) -> ToolResult {
    let pattern = match arg_str(args, "pattern") {
        Ok(v) => v,
        Err(e) => return ToolResult::err(e),
    };
    let matcher = Matcher::new(&pattern);
    let glob = args.str_at("glob").unwrap_or("**/*").to_string();
    let max = args.u64_at("maxResults").unwrap_or(60).min(200) as usize;
    let mut hits: Vec<String> = Vec::new();
    walk(&ctx.workspace, &ctx.workspace, &mut |path, text| {
        // glob 一律按「相对 workspace」匹配。真实验收里模型写 `*.rs` 时，
        // 用绝对路径去比会一个都匹配不到，于是它只好整文件通读——token 就是这么烧掉的。
        let rel = path
            .strip_prefix(&ctx.workspace)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        if hits.len() >= max || !crate::policy::glob_match(&glob, &rel) {
            return;
        }
        for (i, line) in text.lines().enumerate() {
            if hits.len() >= max {
                return;
            }
            if matcher.is_match(line) {
                let shown: String = line.trim().chars().take(200).collect();
                hits.push(format!(
                    "{}:{}: {}",
                    path.strip_prefix(&ctx.workspace)
                        .unwrap_or(path)
                        .to_string_lossy(),
                    i + 1,
                    shown
                ));
            }
        }
    });
    if hits.is_empty() {
        ToolResult::ok("没有匹配")
    } else {
        ToolResult::ok(cap(&hits.join("\n")))
    }
}

/// 扫描时这个目录条目能不能进。
///
/// 名字判定（默认清单 + 单段声明 + 敏感文件名）先挡住绝大多数，`path` 那一次
/// 只在**有人追加过声明**时才付：多段声明（`vendor/keys`）按名字永远排不掉，
/// 只有拿到完整路径才判得出来。敏感名按真实路径再判一次，挡住 `notes.txt -> .env`。
/// 绝对路径声明（`--private ~/.aws`）在工作区内没有对应条目，这一句也不会误伤。
fn private_subtree(workspace: &Path, path: &Path, name: &str) -> bool {
    is_private_dir_name(name) || is_sensitive_or_private(workspace, path)
}

fn walk(workspace: &Path, dir: &Path, visit: &mut impl FnMut(&Path, &str)) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        // 隐私清单只有 `protected` 那一份（默认三项 + `--private` 追加）；
        // 下面其余名字是搜索噪音，不是安全边界。
        if private_subtree(workspace, &path, &name)
            || matches!(name.as_str(), "node_modules" | "target" | ".cargo")
        {
            continue;
        }
        // metadata() 会跟随符号链接。工作区里一个 `alias -> secrets`
        // 就能绕过按名字的跳过表，所以在跟随之前先看真实目标。
        let is_symlink = entry.file_type().map(|t| t.is_symlink()).unwrap_or(false);
        if is_symlink && !symlink_target_is_safe(workspace, &path) {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.is_dir() {
            walk(workspace, &path, visit);
        } else if meta.len() < 512 * 1024 {
            if let Ok(text) = fs::read_to_string(&path) {
                visit(&path, &text);
            }
        }
    }
}

/// 符号链接的真实目标必须仍在工作区内，且不是受保护目录。
///
/// 这是给「搜索/列目录」这种按名字跳过的入口补的：策略层看到的效果目标
/// 是 workspace 根或链接本身，符号链接解析后的位置不在效果里。
fn symlink_target_is_safe(workspace: &Path, path: &Path) -> bool {
    let real = match path.canonicalize() {
        Ok(p) => p,
        Err(_) => return false,
    };
    let ws = workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_path_buf());
    real.starts_with(&ws) && !is_private_path(&ws, &real)
}

fn protected_error(target: &Path) -> String {
    format!(
        "受保护目录不可访问：{}（{}）",
        target.display(),
        private_entries().join("、")
    )
}

/// A tiny matcher: literal text plus `.` and `*`. Not a full regex engine —
/// no dependencies, and (unlike the old backtracking version) no exponential
/// worst case either.
pub struct Matcher {
    parts: Vec<Part>,
}

enum Part {
    Lit(char),
    Any,
    Star,
}

impl Matcher {
    pub fn new(pattern: &str) -> Matcher {
        // 前后各补一个 `*` 把「从任意位置开始、末尾允许剩余」的子串语义
        // 表达成整串匹配，然后用带星号回溯点的贪心算法。
        let mut parts = vec![Part::Star];
        for c in pattern.chars() {
            match c {
                '.' => parts.push(Part::Any),
                '*' => parts.push(Part::Star),
                c => parts.push(Part::Lit(c)),
            }
        }
        parts.push(Part::Star);
        Matcher { parts }
    }

    pub fn is_match(&self, text: &str) -> bool {
        let chars: Vec<char> = text.chars().collect();
        let mut pi = 0usize;
        let mut ti = 0usize;
        // 最近一个 `*` 的位置，以及它当前吃到的文本位置。
        let mut star: Option<usize> = None;
        let mut star_ti = 0usize;
        loop {
            match self.parts.get(pi) {
                Some(Part::Star) => {
                    star = Some(pi);
                    star_ti = ti;
                    pi += 1;
                }
                Some(Part::Any) if ti < chars.len() => {
                    pi += 1;
                    ti += 1;
                }
                Some(Part::Lit(c)) if ti < chars.len() && chars[ti] == *c => {
                    pi += 1;
                    ti += 1;
                }
                _ => {
                    if pi >= self.parts.len() && ti == chars.len() {
                        return true;
                    }
                    // 让最近那个 `*` 多吃一个字符再试一次；没有星号就失败。
                    match star {
                        Some(sp) if star_ti < chars.len() => {
                            star_ti += 1;
                            ti = star_ti;
                            pi = sp + 1;
                        }
                        _ => return false,
                    }
                }
            }
        }
    }
}

fn shell_effects(args: &Json, ctx: &Ctx) -> Vec<Effect> {
    let command = args.str_at("command").unwrap_or("");
    let mut effects = vec![Effect::new(PROC_EXEC, command)];
    // Linux 读侧视图按路径遮住隐私项；命令串检测仍要覆盖 Windows、硬链接
    // 别名与变量/拼接写法，把「可能读取」纳入效果与审批，但不能伪装成
    // 「已经证明读到了什么」。
    if let Some(hit) = crate::protected::mentioned_in_under(&ctx.workspace, command) {
        effects.push(Effect::new(READ_PRIVATE, hit));
    }
    effects
}

fn shell_run(args: &Json, ctx: &Ctx) -> ToolResult {
    let command = match arg_str(args, "command") {
        Ok(v) => v,
        Err(e) => return ToolResult::err(e),
    };
    let timeout = Duration::from_millis(args.u64_at("timeoutMs").unwrap_or(20_000).min(120_000));
    let started = Instant::now();

    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        // raw_arg：命令里带引号时，Command::arg 的转义会让 cmd.exe 解析失败
        c.arg("/C").raw_arg(&command);
        // 先挂起再 spawn：给 Job Object assign 留出窗口，避免 start /b 的
        // 孙进程在 assign 之前逃出 job。只有启用沙箱时才挂起，否则没人恢复。
        if ctx.sandbox.fs {
            c.creation_flags(crate::winsandbox::CREATE_SUSPENDED);
        }
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("sh");
        // 不用 -l：登录 shell 会 source profile，往输出里塞无关噪音（实测首行是 nvm）。
        c.arg("-c").arg(&command);
        c
    };

    // 自成进程组，超时/取消时才能连后代一起收掉
    crate::exec::isolate_group(&mut cmd);

    // OS 沙箱：在子进程 exec 之前上锁。
    // **fail closed**：要沙箱却拿不到沙箱时，命令直接失败，绝不静默降级成无沙箱执行。
    #[cfg(target_os = "linux")]
    let sandbox_label = {
        if ctx.sandbox.fs {
            if let Err(e) = crate::exec::apply_linux_sandbox(&mut cmd, &ctx.workspace, &ctx.sandbox)
            {
                return ToolResult::err(format!(
                    "沙箱不可用（{}）。要么升级内核，要么显式设置 UI_SANDBOX=0 关闭限制——\
                     我们不会假装有沙箱地把命令跑掉。",
                    e
                ));
            }
            format!("landlock:{}", crate::sandbox::abi_version().unwrap_or(0))
        } else {
            "off".to_string()
        }
    };
    // Windows 走另一套机制：Job Object（见 winsandbox.rs）。
    // 它不限制文件系统，但保证进程树回收与资源上限——这是长任务最怕的两件事。
    #[cfg(windows)]
    let mut sandbox_label = if ctx.sandbox.fs {
        crate::winsandbox::describe(&crate::winsandbox::Limits::from_env())
    } else {
        "off".to_string()
    };
    #[cfg(not(any(target_os = "linux", windows)))]
    let sandbox_label = "n/a".to_string();

    // 评审 P1-1g：README 承诺"拿不到沙箱时命令直接失败"，但非 Linux/Windows 平台
    // 之前只是打 n/a 就照常执行。这里补上 fail-closed；要跑就必须显式 UI_SANDBOX=0。
    #[cfg(not(any(target_os = "linux", windows)))]
    if ctx.sandbox.fs {
        return ToolResult::err(
            "当前平台没有可用的文件系统沙箱（只有 Linux Landlock / Windows Job Object）。\
             确认要在此平台执行命令，请显式设置 UI_SANDBOX=0。",
        );
    }

    // 密钥卫生：默认清掉「看起来是密钥」的环境变量再交给子进程。
    // 竞品里只有 dsh 做到这一条（headless-harness-bench 的 T5 实测），
    // 让子进程继承整个父环境等于把 operator 的凭据交给模型调用的命令。
    let scrubbed = if ctx.env_scrub {
        crate::exec::scrub_env(&mut cmd)
    } else {
        0
    };

    let mut child = match cmd
        .current_dir(&ctx.workspace)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return ToolResult::err(format!("启动失败: {}", e)),
    };

    // Windows：把子进程放进 Job。放在 spawn 之后是权衡——
    // 严格做法是 CREATE_SUSPENDED 再 Assign（见 docs/25），但这里窗口极短，
    // 且 KILL_ON_JOB_CLOSE 仍然能保证之后的回收。
    #[cfg(windows)]
    let job = if ctx.sandbox.fs {
        match crate::winsandbox::Job::assign(child.id(), &crate::winsandbox::Limits::from_env()) {
            Ok(j) => {
                // assign 成功后才恢复主线程；assign 失败时子进程仍挂起，直接杀。
                if let Err(e) = crate::winsandbox::Job::resume(child.id()) {
                    j.terminate();
                    let _ = child.kill();
                    crate::exec::kill_tree(child.id());
                    let _ = child.wait();
                    return ToolResult {
                        ok: false,
                        content: String::new(),
                        error: Some(format!("Windows Job 已建立但恢复进程失败: {}", e)),
                        meta: Json::obj(vec![("sandbox", Json::from("resume-failed"))]),
                    };
                }
                sandbox_label = format!("job:{}", child.id());
                Some(j)
            }
            Err(e) => {
                // 与 Linux Landlock 一致：要沙箱却拿不到沙箱时，命令不能跑。
                let _ = child.kill();
                crate::exec::kill_tree(child.id());
                let _ = child.wait();
                return ToolResult {
                    ok: false,
                    content: String::new(),
                    error: Some(format!(
                        "Windows Job Object 不可用（{}）；拒绝在无进程树约束的情况下执行",
                        e
                    )),
                    meta: Json::obj(vec![("sandbox", Json::from("unavailable"))]),
                };
            }
        }
    } else {
        None
    };

    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (out_tx, out_rx) = mpsc::channel();
    let (err_tx, err_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = out_tx.send(read_capped(stdout, MAX_CHILD_CAPTURE));
    });
    std::thread::spawn(move || {
        let _ = err_tx.send(read_capped(stderr, MAX_CHILD_CAPTURE));
    });

    let deadline = started + timeout;
    let mut timed_out = false;
    let status = loop {
        if ctx.cancel.is_cancelled() {
            #[cfg(windows)]
            if let Some(j) = &job {
                j.terminate();
            }
            crate::exec::kill_tree(child.id());
            let _ = child.wait();
            return ToolResult::err("cancelled：用户取消了这条命令");
        }
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    #[cfg(windows)]
                    if let Some(j) = &job {
                        j.terminate();
                    }
                    crate::exec::kill_tree(child.id());
                    break child.wait().ok();
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => break None,
        }
    };

    // 命令正常结束时也要收尾：`start /b` 这类命令会留下后台子进程，
    // 「关句柄才杀」不够硬——显式 TerminateJobObject，保证不留孤儿。
    #[cfg(windows)]
    if let Some(j) = &job {
        j.terminate();
    }

    // 不 join：杀掉 -pgid 后仍可能有 setsid 的孙进程持有 stdout 写端，
    // join 会无限等，等于让 timeoutMs 失效。这里最多等 2 秒，拿不到就
    // 明确标记输出未完全回收，而不是把整个 turn 卡死。
    let out_res = out_rx.recv_timeout(Duration::from_secs(2));
    let err_res = err_rx.recv_timeout(Duration::from_secs(2));
    let output_drained = out_res.is_ok() && err_res.is_ok();
    let out = out_res.unwrap_or_default();
    let err = err_res.unwrap_or_default();
    let duration = started.elapsed().as_millis() as u64;
    let combined = [out, err]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let code = status.and_then(|s| s.code()).unwrap_or(-1);
    ToolResult {
        ok: code == 0,
        // 不在工具层再 cap 到 16KB：那会把 spill 的“全文”也变成截断文本。
        // 捕获阶段已有 8MiB 硬上限，完整内容交给 Agent 的 retain_tool_output
        // 决定“进上下文多少、落盘多少”。
        content: if combined.is_empty() {
            "(无输出)".to_string()
        } else {
            combined
        },
        error: if code == 0 {
            None
        } else {
            Some(format!("退出码 {}", code))
        },
        meta: Json::obj(vec![
            ("status", Json::from(code)),
            ("durationMs", Json::from(duration)),
            ("timedOut", Json::Bool(timed_out)),
            ("outputDrained", Json::Bool(output_drained)),
            // 审计用：这条命令拿到的环境里，有几个密钥类变量被剔掉了
            ("envScrubbed", Json::from(scrubbed)),
            // 沙箱状态进 meta：事后能回答"这条命令当时被限制到什么程度"
            ("sandbox", Json::from(sandbox_label.as_str())),
        ]),
    }
}

fn skill_effects(_args: &Json, ctx: &Ctx) -> Vec<Effect> {
    vec![Effect::new(
        FS_READ,
        ctx.workspace.to_string_lossy().to_string(),
    )]
}

fn skill_run(args: &Json, ctx: &Ctx) -> ToolResult {
    let name = match arg_str(args, "name") {
        Ok(v) => v,
        Err(e) => return ToolResult::err(e),
    };
    let cat = Catalog::discover(&ctx.workspace);
    if cat.is_empty() {
        return ToolResult::err("这个工作区没有 skill（放在 skills/<名字>/SKILL.md）");
    }
    match cat.find(&name) {
        Some(s) => ToolResult::ok(s.body.clone()),
        None => {
            let names = cat
                .skills
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>()
                .join("、");
            ToolResult::err(format!("没有叫 {} 的 skill。可用：{}", name, names))
        }
    }
}

/// 协作模式专用的「提交计划」工具。
///
/// 为什么要一个工具而不是让模型在正文里写 JSON：内核的输出协议要求整条回复
/// 是一个 `{content, toolCalls}` 对象，正文里再嵌 JSON 会违反协议——
/// 真模型会（正确地）拒绝。用工具调用提交，既合规又可审计。
pub fn plan_tool() -> Tool {
    Tool {
        name: "plan",
        summary: "提交任务拆分计划：parallel 是并行的子任务列表",
        idempotent: true,
        params: &[
            ("parallel", "array of {prompt}", true),
            ("summary", "string", false),
        ],
        effects: |_args, _ctx| Vec::new(),
        run: |args, _ctx| {
            let n = args.arr_at("parallel").map(|a| a.len()).unwrap_or(0);
            if n == 0 {
                return ToolResult::err("parallel 不能为空");
            }
            ToolResult::ok(format!("计划已记录：{} 个并行子任务", n))
        },
    }
}

pub fn registry() -> Vec<Tool> {
    vec![
        Tool {
            name: "grep",
            summary: "正则搜索（POSIX ERE）：返回 路径:行号:内容，可用 include 限定文件",
            idempotent: true,
            params: &[
                ("pattern", "string", true),
                ("path", "string", false),
                ("include", "string (glob)", false),
                ("ignoreCase", "bool", false),
                ("maxHits", "number", false),
            ],
            effects: |args, ctx| {
                let p = args.str_at("path").unwrap_or(".");
                vec![Effect::new(
                    "fs.read",
                    ctx.resolve(p).to_string_lossy().to_string(),
                )]
            },
            run: |args, ctx| run_grep(args, ctx),
        },
        Tool {
            name: "patch",
            summary: "按 unified diff 修改文件（@@ 块，带上下文）；比整文件覆盖更安全",
            idempotent: false,
            params: &[("path", "string", true), ("diff", "string (unified)", true)],
            effects: |args, ctx| {
                let p = args.str_at("path").unwrap_or("");
                vec![Effect::new(
                    "fs.write",
                    ctx.resolve(p).to_string_lossy().to_string(),
                )]
            },
            run: |args, ctx| run_patch(args, ctx),
        },
        Tool {
            name: "todo",
            summary: "任务清单：add / done / list，存在 .ui/todos.json",
            idempotent: false,
            params: &[
                ("action", "add|done|list", true),
                ("text", "string", false),
                ("index", "number", false),
            ],
            effects: |_args, _ctx| Vec::new(),
            run: |args, ctx| run_todo(args, ctx),
        },
        Tool {
            name: "tree",
            summary: "列目录树（跳过 .git/target/node_modules/.ui），可限深度",
            idempotent: true,
            params: &[
                ("path", "string", false),
                ("depth", "number", false),
                ("maxEntries", "number", false),
            ],
            effects: |args, ctx| {
                let p = args.str_at("path").unwrap_or(".");
                vec![Effect::new(
                    "fs.read",
                    ctx.resolve(p).to_string_lossy().to_string(),
                )]
            },
            run: |args, ctx| run_tree(args, ctx),
        },
        Tool {
            name: "fs_mv",
            summary: "移动/重命名文件或目录（源和目标都必须在工作区内）",
            idempotent: false,
            params: &[("from", "string", true), ("to", "string", true)],
            effects: |args, ctx| {
                vec![
                    Effect::new(
                        "fs.write",
                        ctx.resolve(args.str_at("from").unwrap_or(""))
                            .to_string_lossy()
                            .to_string(),
                    ),
                    Effect::new(
                        "fs.write",
                        ctx.resolve(args.str_at("to").unwrap_or(""))
                            .to_string_lossy()
                            .to_string(),
                    ),
                ]
            },
            run: |args, ctx| run_mv(args, ctx),
        },
        Tool {
            name: "plugin_call",
            summary: "调用本地插件工具：{plugin, tool, args}（插件名见提示清单）",
            idempotent: false,
            params: &[
                ("plugin", "string", true),
                ("tool", "string", true),
                ("args", "object", false),
            ],
            effects: |args, ctx| {
                let plugin = args.str_at("plugin").unwrap_or("");
                let tool = args.str_at("tool").unwrap_or("");
                match &ctx.plugins {
                    // 用插件**声明**的效果，而不是我们猜的
                    Some(set) => set.effects_for(plugin, tool, &ctx.workspace),
                    None => vec![Effect::new(
                        "proc.exec",
                        format!("plugin:{}:{}", plugin, tool),
                    )],
                }
            },
            run: |args, ctx| {
                let plugin = args.str_at("plugin").unwrap_or("");
                let tool = args.str_at("tool").unwrap_or("");
                if plugin.is_empty() || tool.is_empty() {
                    return ToolResult::err("plugin_call 需要 plugin 与 tool");
                }
                let set = match &ctx.plugins {
                    Some(s) => s,
                    None => return ToolResult::err("没有配置插件（需 --plugins FILE 显式加载）"),
                };
                let payload = args.get("args").cloned().unwrap_or(Json::Obj(vec![]));
                match set.call(
                    plugin,
                    tool,
                    &payload,
                    ctx.env_scrub,
                    &ctx.workspace,
                    &ctx.sandbox,
                ) {
                    Ok(text) => ToolResult::ok(text),
                    Err(e) => ToolResult::err(e),
                }
            },
        },
        Tool {
            name: "mcp_call",
            summary: "调用外部 MCP 工具：{server, tool, args}（工具名见提示里的 MCP 清单）",
            idempotent: false,
            params: &[
                ("server", "string", true),
                ("tool", "string", true),
                ("args", "object", false),
            ],
            effects: |args, _ctx| {
                let server = args.str_at("server").unwrap_or("");
                let tool = args.str_at("tool").unwrap_or("");
                vec![Effect::new("proc.exec", format!("mcp:{}:{}", server, tool))]
            },
            run: |args, ctx| {
                let server = args.str_at("server").unwrap_or("");
                let tool = args.str_at("tool").unwrap_or("");
                if server.is_empty() || tool.is_empty() {
                    return ToolResult::err("mcp_call 需要 server 与 tool");
                }
                let hub = match &ctx.mcp {
                    Some(h) => h,
                    None => {
                        return ToolResult::err(
                            "没有配置 MCP server（启动时加 --mcp <config.json>）",
                        )
                    }
                };
                let payload = args.get("args").cloned().unwrap_or(Json::Obj(vec![]));
                let mut guard = match hub.lock() {
                    Ok(g) => g,
                    Err(_) => return ToolResult::err("MCP 锁已损坏"),
                };
                match guard.call(server, tool, payload) {
                    Ok(text) => ToolResult::ok(text),
                    Err(e) => ToolResult::err(e),
                }
            },
        },
        Tool {
            name: "fs_read",
            summary: "读 UTF-8 文本文件，可按行取窗口",
            idempotent: true,
            params: &[
                ("path", "string", true),
                ("offset", "int", false),
                ("limit", "int", false),
            ],
            effects: fs_read_effects,
            run: fs_read_run,
        },
        Tool {
            name: "fs_write",
            summary: "创建或整体覆盖一个文件（原子写）",
            idempotent: false,
            params: &[("path", "string", true), ("content", "string", true)],
            effects: fs_write_effects,
            run: fs_write_run,
        },
        Tool {
            name: "fs_edit",
            summary: "替换文件里一处刚读到的精确原文；新增内容请用 fs_append",
            idempotent: false,
            params: &[
                ("path", "string", true),
                ("old", "string", true),
                ("new", "string", true),
                ("replaceAll", "bool", false),
            ],
            effects: fs_edit_effects,
            run: fs_edit_run,
        },
        Tool {
            name: "fs_append",
            summary: "把 text 原样追加到已存在文件末尾（不补换行；新建用 fs_write）",
            idempotent: false,
            params: &[("path", "string", true), ("text", "string", true)],
            effects: fs_append_effects,
            run: fs_append_run,
        },
        Tool {
            name: "fs_search",
            summary: "按模式搜索文本（. 和 * 是通配）",
            idempotent: true,
            params: &[
                ("pattern", "string", true),
                ("glob", "string", false),
                ("maxResults", "int", false),
            ],
            effects: fs_search_effects,
            run: fs_search_run,
        },
        Tool {
            name: "skill",
            summary: "按名字加载一个 skill 的正文（目录见提示）",
            idempotent: true,
            params: &[("name", "string", true)],
            effects: skill_effects,
            run: skill_run,
        },
        Tool {
            name: "shell",
            summary: "执行一条命令",
            idempotent: false,
            params: &[("command", "string", true), ("timeoutMs", "int", false)],
            effects: shell_effects,
            run: shell_run,
        },
    ]
}

pub fn find<'a>(tools: &'a [Tool], name: &str) -> Option<&'a Tool> {
    tools.iter().find(|t| t.name == name)
}

/// UI 展示用工具分类。分类只在这里定义一次，`/api/meta` 直接输出给前端。
pub fn category(name: &str) -> &'static str {
    match name {
        "plan" | "todo" => "任务",
        "grep" | "patch" | "fs_search" => "代码",
        "shell" => "命令",
        "tree" | "fs_read" | "fs_write" | "fs_edit" | "fs_append" | "fs_mv" => "文件",
        "plugin_call" | "mcp_call" => "扩展",
        "skill" => "上下文",
        _ => "其它",
    }
}

/// 一次调用是否在声明里写了工作区。
///
/// 只认 `fs.write`：`fs_write` / `fs_edit` / `fs_append` / `fs_mv` / `patch` 与
/// 插件声明的文件写都是这一个效果。`proc.exec`（shell / 插件 / MCP）只声明
/// "要不要执行"，命令内部改了什么不在声明里——把它算成写，会让一条 `ls`
/// 就满足 `--require-write`，等于把"零写收工"重新放回来。
pub fn is_write_effect(effect: &Effect) -> bool {
    effect.kind == crate::policy::FS_WRITE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Ctx {
        let dir = std::env::temp_dir().join(format!("ui-tools-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        Ctx {
            workspace: dir,
            ..Default::default()
        }
    }

    #[test]
    fn grep_single_file_returns_match() {
        let c = ctx();
        fs::write(
            c.workspace.join("README.md"),
            "line1\nline2\nline3\nline4\nthis project pins urllib3>=1.26,<3\n",
        )
        .unwrap();
        let tools = registry();
        let r = (find(&tools, "grep").unwrap().run)(
            &Json::obj(vec![
                ("pattern", Json::from("urllib3")),
                ("path", Json::from("README.md")),
            ]),
            &c,
        );
        assert!(r.ok, "grep 单文件应成功：{:?}", r.error);
        assert!(
            r.content.contains("README.md:5:this project pins urllib3"),
            "grep 单文件命中被丢弃：{}",
            r.content
        );
        let body = literal_search(
            &c.workspace,
            &c.workspace.join("README.md"),
            "urllib3",
            None,
            false,
            10,
        )
        .unwrap();
        assert!(
            body.contains("README.md:5:this project pins urllib3"),
            "literal_search 单文件命中被丢弃：{}",
            body
        );
    }

    #[test]
    fn writes_then_reads_then_edits() {
        let c = ctx();
        let tools = registry();

        let r = (find(&tools, "fs_write").unwrap().run)(
            &Json::obj(vec![
                ("path", Json::from("a.txt")),
                ("content", Json::from("hello\nworld\n")),
            ]),
            &c,
        );
        assert!(r.ok, "{:?}", r.error);

        let r = (find(&tools, "fs_read").unwrap().run)(
            &Json::obj(vec![
                ("path", Json::from("a.txt")),
                ("offset", Json::from(2u64)),
            ]),
            &c,
        );
        assert!(r.ok);
        assert!(r.content.contains("world"));

        let r = (find(&tools, "fs_edit").unwrap().run)(
            &Json::obj(vec![
                ("path", Json::from("a.txt")),
                ("old", Json::from("world")),
                ("new", Json::from("ui")),
            ]),
            &c,
        );
        assert!(r.ok, "{:?}", r.error);
    }

    #[test]
    fn edit_refuses_ambiguous_match() {
        let c = ctx();
        let tools = registry();
        (find(&tools, "fs_write").unwrap().run)(
            &Json::obj(vec![
                ("path", Json::from("dup.txt")),
                ("content", Json::from("aa bb aa")),
            ]),
            &c,
        );
        let r = (find(&tools, "fs_edit").unwrap().run)(
            &Json::obj(vec![
                ("path", Json::from("dup.txt")),
                ("old", Json::from("aa")),
                ("new", Json::from("cc")),
            ]),
            &c,
        );
        assert!(!r.ok);
        assert!(r.error.unwrap().contains("2 次"));
    }

    #[test]
    fn edit_distinguishes_unreadable_text_from_a_missing_file() {
        let c = ctx();
        fs::write(c.workspace.join("binary.dat"), [0xff, 0xfe]).unwrap();
        let r = (find(&registry(), "fs_edit").unwrap().run)(
            &Json::obj(vec![
                ("path", Json::from("binary.dat")),
                ("old", Json::from("before")),
                ("new", Json::from("after")),
            ]),
            &c,
        );
        assert!(!r.ok);
        let error = r.error.unwrap();
        assert!(error.starts_with("读取文件失败: "), "{error}");
        assert!(!error.starts_with("文件不存在: "), "{error}");
    }

    /// 正式评测里 28 个"一个字都没改"的修改任务，靠的就是一句读不出下一步的
    /// "没找到要替换的原文"（`docs/58-improvement-roadmap.md` §2 F1）。
    /// 这条测试钉住两点：回执必须给出下一步，且不得把文件正文抄进错误串。
    #[test]
    fn edit_failure_receipt_names_the_way_out_without_echoing_content() {
        let c = ctx();
        let body = "a\nsk-live-token-42\nc\n";
        fs::write(c.workspace.join("nochange.txt"), body).unwrap();
        let r = (find(&registry(), "fs_edit").unwrap().run)(
            &Json::obj(vec![
                ("path", Json::from("nochange.txt")),
                ("old", Json::from("不存在的原文")),
                ("new", Json::from("x")),
            ]),
            &c,
        );
        let error = r.error.unwrap();
        assert!(error.starts_with("没找到要替换的原文"), "{error}");
        assert!(error.contains("3 行"), "{error}");
        assert!(error.contains("fs_read"), "{error}");
        assert!(error.contains("fs_append"), "{error}");
        assert!(!error.contains("sk-live-token-42"), "回执不得回显正文：{error}");
    }

    #[test]
    fn ambiguous_edit_receipt_gives_line_numbers_not_content() {
        let c = ctx();
        fs::write(
            c.workspace.join("dup.txt"),
            "x\nreturn 1\ny\nreturn 1\nz\nreturn 1\n",
        )
        .unwrap();
        let r = (find(&registry(), "fs_edit").unwrap().run)(
            &Json::obj(vec![
                ("path", Json::from("dup.txt")),
                ("old", Json::from("return 1")),
                ("new", Json::from("return 2")),
            ]),
            &c,
        );
        let error = r.error.unwrap();
        assert!(error.starts_with("原文出现 3 次"), "{error}");
        assert!(error.contains("起始行：2、4、6"), "{error}");
        assert!(!error.contains("return 1"), "回执不得回显正文：{error}");
        assert!(error.contains("fs_append"), "{error}");
        assert_eq!(
            fs::read_to_string(c.workspace.join("dup.txt")).unwrap(),
            "x\nreturn 1\ny\nreturn 1\nz\nreturn 1\n"
        );
    }

    #[test]
    fn empty_old_is_reported_as_a_bad_parameter() {
        let c = ctx();
        fs::write(c.workspace.join("empty-old.txt"), "a\nb\n").unwrap();
        let r = (find(&registry(), "fs_edit").unwrap().run)(
            &Json::obj(vec![
                ("path", Json::from("empty-old.txt")),
                ("old", Json::from("")),
                ("new", Json::from("z")),
            ]),
            &c,
        );
        let error = r.error.unwrap();
        assert!(error.starts_with("参数 `old` 不能为空"), "{error}");
        assert_eq!(
            fs::read_to_string(c.workspace.join("empty-old.txt")).unwrap(),
            "a\nb\n"
        );
    }

    #[test]
    fn fs_append_writes_text_verbatim_at_the_end() {
        let c = ctx();
        let p = c.workspace.join("append.txt");
        fs::write(&p, "line1\n").unwrap();
        let tools = registry();
        let tool = find(&tools, "fs_append").unwrap();
        let r = (tool.run)(
            &Json::obj(vec![
                ("path", Json::from("append.txt")),
                ("text", Json::from("line2\n")),
            ]),
            &c,
        );
        assert!(r.ok, "{:?}", r.error);
        assert_eq!(fs::read_to_string(&p).unwrap(), "line1\nline2\n");

        // 不补换行是刻意的：悄悄改写参数属于"把失败当成功"那一类教训。
        let r2 = (tool.run)(
            &Json::obj(vec![
                ("path", Json::from("append.txt")),
                ("text", Json::from("tail")),
            ]),
            &c,
        );
        assert!(r2.ok, "{:?}", r2.error);
        assert!(r2.content.contains("未自动补换行"), "{}", r2.content);
        assert_eq!(fs::read_to_string(&p).unwrap(), "line1\nline2\ntail");
    }

    #[test]
    fn fs_append_neither_creates_files_nor_touches_protected_targets() {
        let c = ctx();
        let tools = registry();
        let tool = find(&tools, "fs_append").unwrap();
        let missing = (tool.run)(
            &Json::obj(vec![
                ("path", Json::from("never-created.txt")),
                ("text", Json::from("x")),
            ]),
            &c,
        );
        let error = missing.error.unwrap();
        assert!(error.starts_with("文件不存在: "), "{error}");
        assert!(error.contains("fs_write"), "{error}");
        assert!(
            !c.workspace.join("never-created.txt").exists(),
            "路径写错不能顺手新建一个文件"
        );

        fs::write(c.workspace.join(".env"), "A=1\n").unwrap();
        let protected = (tool.run)(
            &Json::obj(vec![
                ("path", Json::from(".env")),
                ("text", Json::from("B=2\n")),
            ]),
            &c,
        );
        assert!(protected.error.unwrap().contains("受保护目录不可访问"));
        assert_eq!(fs::read_to_string(c.workspace.join(".env")).unwrap(), "A=1\n");

        let empty = (tool.run)(
            &Json::obj(vec![
                ("path", Json::from("append.txt")),
                ("text", Json::from("")),
            ]),
            &c,
        );
        assert!(empty.error.unwrap().starts_with("参数 `text` 不能为空"));
    }

    #[test]
    fn fs_append_declares_one_write_effect_and_is_not_idempotent() {
        let c = ctx();
        let tools = registry();
        let tool = find(&tools, "fs_append").unwrap();
        assert!(!tool.idempotent, "重复追加会重复写内容");
        let effects = (tool.effects)(
            &Json::obj(vec![
                ("path", Json::from("src/app.js")),
                ("text", Json::from("x")),
            ]),
            &c,
        );
        assert_eq!(effects.len(), 1);
        assert_eq!(effects[0].kind, crate::policy::FS_WRITE);
        assert!(effects[0].target.ends_with("src/app.js"), "{}", effects[0].target);
        assert_eq!(
            registry()
                .iter()
                .filter(|t| t.name == "fs_append")
                .count(),
            1,
            "内置清单只能有一份"
        );
    }

    #[test]
    fn search_glob_matches_relative_paths() {
        let c = ctx();
        (find(&registry(), "fs_write").unwrap().run)(
            &Json::obj(vec![
                ("path", Json::from("sub/one.rs")),
                ("content", Json::from("fn target_here() {}\n")),
            ]),
            &c,
        );
        // `*.rs` 只匹配当前层；`**/*.rs` 递归。两者都不该受绝对路径影响。
        let r = (find(&registry(), "fs_search").unwrap().run)(
            &Json::obj(vec![("pattern", Json::from("target_here"))]),
            &c,
        );
        assert!(r.ok, "{:?}", r.error);
        assert!(r.content.contains("sub/one.rs"), "{}", r.content);
    }

    #[test]
    fn shell_reports_exit_code() {
        let c = ctx();
        let tools = registry();
        let r = (find(&tools, "shell").unwrap().run)(
            &Json::obj(vec![("command", Json::from("exit 3"))]),
            &c,
        );
        assert!(!r.ok);
        assert_eq!(
            r.meta.num_at("status"),
            Some(3.0),
            "{}",
            r.error.unwrap_or_default()
        );
    }

    #[test]
    fn shell_effects_mark_private_path_mentions_without_treating_them_as_reads() {
        let _g = crate::protected::private_test_guard();
        crate::protected::clear_private();
        crate::protected::add_private("vendor/keys").unwrap();
        let c = ctx();
        for (command, expected) in [
            ("cat ./secrets/api.txt", Some("secrets")),
            ("cat SECRETS/api.txt", Some("secrets")),
            ("cat vendor/keys/deploy.pem", Some("vendor/keys")),
            ("git status", None),
        ] {
            let effects = shell_effects(&Json::obj(vec![("command", Json::from(command))]), &c);
            assert_eq!(effects[0].kind, PROC_EXEC);
            let private: Vec<&Effect> = effects.iter().filter(|e| e.kind == READ_PRIVATE).collect();
            assert_eq!(
                private.len(),
                usize::from(expected.is_some()),
                "{}",
                command
            );
            if let Some(target) = expected {
                assert_eq!(private[0].target, target);
            }
        }

        // 工作区自己的父目录叫 secrets，不代表工作区里的普通文件也隐私。
        let nested = Ctx {
            workspace: PathBuf::from("/home/me/secrets/project"),
            ..Default::default()
        };
        let effects = shell_effects(
            &Json::obj(vec![(
                "command",
                Json::from("cat /home/me/secrets/project/notes.txt"),
            )]),
            &nested,
        );
        assert!(!effects.iter().any(|e| e.kind == READ_PRIVATE));
    }

    /// 四个读取入口共用 `protected` 的那一份清单（默认三项 + `--private`）：
    /// fs_search 的 walk、系统 grep（--exclude-dir）、无 grep 时的
    /// literal_search、tree。
    ///
    /// 修复前：fs_search / grep 会返回 canary；tree(path="secrets") 会成功
    /// 列出 astra.json；literal_search 也会返回 canary。四条断言各自会失败。
    #[test]
    fn every_read_entry_skips_protected_dirs() {
        let c = ctx();
        let tools = registry();
        // 用清单本身而不是字面量 "secrets"：清单改了，这个测试跟着走。
        let protected = private_dir_names()[0].clone();
        let protected = protected.as_str();
        let protected_dir = c.workspace.join(protected);
        fs::create_dir_all(&protected_dir).unwrap();
        fs::write(
            protected_dir.join("astra.json"),
            "{\"api_key\":\"sk-LEAK-CANARY-1234\"}\n",
        )
        .unwrap();
        fs::write(c.workspace.join("main.rs"), "fn main() {}\n").unwrap();

        // ① fs_search 的 walk
        let r = (find(&tools, "fs_search").unwrap().run)(
            &Json::obj(vec![("pattern", Json::from("sk-LEAK-CANARY"))]),
            &c,
        );
        assert!(r.ok, "{:?}", r.error);
        assert!(
            !r.content.contains("sk-LEAK-CANARY"),
            "fs_search 读到了受保护目录：{}",
            r.content
        );

        // ② 系统 grep（--exclude-dir）与 ③ 无 grep 时的 literal_search
        let r = (find(&tools, "grep").unwrap().run)(
            &Json::obj(vec![
                ("pattern", Json::from("sk-LEAK-CANARY")),
                ("path", Json::from(".")),
            ]),
            &c,
        );
        assert!(
            !r.content.contains("sk-LEAK-CANARY"),
            "grep 读到了受保护目录：{}",
            r.content
        );
        let r = (find(&tools, "grep").unwrap().run)(
            &Json::obj(vec![
                ("pattern", Json::from("api_key")),
                ("path", Json::from(protected)),
            ]),
            &c,
        );
        assert!(!r.ok, "grep(path=受保护目录) 必须被拒绝：{}", r.content);
        assert!(!r.content.contains("sk-LEAK-CANARY"));

        let body = literal_search(
            &c.workspace,
            &c.workspace,
            "sk-LEAK-CANARY",
            None,
            false,
            100,
        )
        .unwrap();
        assert!(
            !body.contains("sk-LEAK-CANARY"),
            "literal_search 读到了受保护目录：{}",
            body
        );
        assert!(
            literal_search(&c.workspace, &protected_dir, "api_key", None, false, 100).is_err(),
            "literal_search(path=受保护目录) 必须返回错误"
        );

        // ④ tree：列工作区时不能出现受保护目录；直接指向它必须被拒。
        let r =
            (find(&tools, "tree").unwrap().run)(&Json::obj(vec![("path", Json::from("."))]), &c);
        assert!(r.ok, "{:?}", r.error);
        assert!(
            !r.content.contains("astra.json"),
            "tree 列出了：{}",
            r.content
        );
        assert!(
            !r.content.contains(protected),
            "tree 在根目录列出受保护目录：{}",
            r.content
        );
        let r = (find(&tools, "tree").unwrap().run)(
            &Json::obj(vec![("path", Json::from(protected))]),
            &c,
        );
        assert!(!r.ok, "tree(path=受保护目录) 必须被拒绝：{}", r.content);
        assert!(!r.content.contains("astra.json"));

        // 符号链接别名：按名字的跳过表挡不住，真实路径检查必须挡住。
        #[cfg(unix)]
        {
            let alias = c.workspace.join("alias");
            let _ = std::fs::remove_file(&alias);
            std::os::unix::fs::symlink(&protected_dir, &alias).unwrap();
            let r = (find(&tools, "fs_search").unwrap().run)(
                &Json::obj(vec![("pattern", Json::from("sk-LEAK-CANARY"))]),
                &c,
            );
            assert!(
                !r.content.contains("sk-LEAK-CANARY"),
                "fs_search 经符号链接别名读到了受保护目录：{}",
                r.content
            );
        }
    }

    /// 追加声明（`--private` / `UI_PRIVATE`）走的是**同一套**读取入口，
    /// 不是只多了一条策略规则：策略在 `run` 之外，直接调工具的路径不经过它。
    ///
    /// 这里用 `vendor/keys`（多段）而不是再造一个默认目录名：多段声明按
    /// 连续段匹配，`--exclude-dir` 那种「只认名字」的排法必然漏，正好把
    /// 「结果侧还要再过一遍路径判定」这条钉住。
    #[test]
    fn declared_private_dir_is_skipped_by_read_entries() {
        let _g = crate::protected::private_test_guard();
        crate::protected::clear_private();
        crate::protected::add_private("vendor/keys").unwrap();
        let c = ctx();
        let tools = registry();
        let hidden = c.workspace.join("vendor/keys");
        fs::create_dir_all(&hidden).unwrap();
        fs::write(
            hidden.join("deploy.pem"),
            "PRIVATE-EJ-9988\napi_key = sk-DECL-CANARY\n",
        )
        .unwrap();
        fs::write(c.workspace.join("main.rs"), "fn main() {}\n").unwrap();

        // ① fs_search 的 walk：按段跳过，连目录都不进
        let r = (find(&tools, "fs_search").unwrap().run)(
            &Json::obj(vec![("pattern", Json::from("sk-DECL-CANARY"))]),
            &c,
        );
        assert!(r.ok, "{:?}", r.error);
        assert!(
            !r.content.contains("sk-DECL-CANARY"),
            "fs_search 读到了声明的隐私路径：{}",
            r.content
        );

        // ② grep：--exclude-dir 只认名字，多段声明靠结果侧过滤兜住
        let r = (find(&tools, "grep").unwrap().run)(
            &Json::obj(vec![
                ("pattern", Json::from("sk-DECL-CANARY")),
                ("path", Json::from(".")),
            ]),
            &c,
        );
        assert!(
            !r.content.contains("sk-DECL-CANARY"),
            "grep 读到了声明的隐私路径：{}",
            r.content
        );
        // 直接指向它必须被拒（不是"返回空"——空会让人以为真的没有这个文件）
        let r = (find(&tools, "grep").unwrap().run)(
            &Json::obj(vec![
                ("pattern", Json::from("api_key")),
                ("path", Json::from("vendor/keys")),
            ]),
            &c,
        );
        assert!(!r.ok, "grep(path=声明路径) 必须被拒绝：{}", r.content);
        assert!(
            r.error.unwrap_or_default().contains("vendor/keys"),
            "拒绝信息要回显生效清单"
        );

        // ③ tree：既不列出，也不能被直接展开
        let r =
            (find(&tools, "tree").unwrap().run)(&Json::obj(vec![("path", Json::from("."))]), &c);
        assert!(r.ok, "{:?}", r.error);
        assert!(
            !r.content.contains("deploy.pem"),
            "tree 列出了声明的隐私路径：{}",
            r.content
        );
        let r = (find(&tools, "tree").unwrap().run)(
            &Json::obj(vec![("path", Json::from("vendor/keys"))]),
            &c,
        );
        assert!(!r.ok, "tree(path=声明路径) 必须被拒绝：{}", r.content);

        // ④ 写也一样：往隐私路径里落盘不因为"目录是人自己加的"就放宽
        let r = (find(&tools, "fs_write").unwrap().run)(
            &Json::obj(vec![
                ("path", Json::from("vendor/keys/notes.txt")),
                ("content", Json::from("x")),
            ]),
            &c,
        );
        assert!(!r.ok, "fs_write 写进声明的隐私路径：{}", r.content);

        crate::protected::clear_private();
    }

    #[test]
    fn declarations_reach_the_rejection_message() {
        let _g = crate::protected::private_test_guard();
        crate::protected::clear_private();
        crate::protected::add_private("vendor/keys").unwrap();
        let c = ctx();
        let tools = registry();
        let r = (find(&tools, "tree").unwrap().run)(
            &Json::obj(vec![("path", Json::from("vendor/keys"))]),
            &c,
        );
        assert!(!r.ok);
        // 模型只看到「不允许」是不够的：不告诉它清单上有什么，它只会反复试。
        assert!(
            r.error.unwrap_or_default().contains("vendor/keys"),
            "拒绝信息里要印出生效清单"
        );
        crate::protected::clear_private();
    }

    // ── 读取边界：真实路径 + 敏感文件名（评审 N-P0-1） ──

    /// 带真实目录的工作区：边界判定要 canonicalize，共享的 `ctx()` 不够干净。
    fn boundary_ctx(tag: &str) -> Ctx {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("ui-boundary-{}-{}-{}", tag, std::process::id(), n));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Ctx {
            workspace: dir.canonicalize().unwrap(),
            ..Default::default()
        }
    }

    fn run_read(c: &Ctx, path: &str) -> ToolResult {
        (find(&registry(), "fs_read").unwrap().run)(&Json::obj(vec![("path", Json::from(path))]), c)
    }

    /// 评审 N-P0-1：`.ui/tool-output/` 是唯一读例外，但例外只对**真实路径**
    /// 落在这个目录里的普通文件成立。`.ui/tool-output/link` 这个名字在例外
    /// 目录里，软链的 target 却可以是 secrets 里的密钥或工作区外的文件。
    #[test]
    fn fs_read_does_not_lend_the_tool_output_exception_to_symlinks() {
        let _g = crate::protected::private_test_guard();
        crate::protected::clear_private();
        let c = boundary_ctx("link");
        let ws = &c.workspace;
        fs::create_dir_all(ws.join(".ui/tool-output")).unwrap();
        fs::create_dir_all(ws.join("secrets")).unwrap();
        fs::write(
            ws.join("secrets/astra.json"),
            "{\"api_key\":\"sk-LINK-CANARY\"}\n",
        )
        .unwrap();
        let outside = std::env::temp_dir().join(format!("ui-boundary-out-{}", std::process::id()));
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("thing.txt"), "OUTSIDE-CANARY\n").unwrap();

        // 正常的截断缓存照旧能按需读回全文（原有回归，别一起修坏）
        fs::write(ws.join(".ui/tool-output/ok.txt"), "line-1\nline-2\n").unwrap();
        let ok = run_read(&c, ".ui/tool-output/ok.txt");
        assert!(ok.ok, "{:?}", ok.error);
        assert!(ok.content.contains("line-2"), "{}", ok.content);

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(
                ws.join("secrets/astra.json"),
                ws.join(".ui/tool-output/link"),
            )
            .unwrap();
            std::os::unix::fs::symlink(
                outside.join("thing.txt"),
                ws.join(".ui/tool-output/link-out"),
            )
            .unwrap();
            for (path, canary) in [
                (".ui/tool-output/link", "sk-LINK-CANARY"),
                (".ui/tool-output/link-out", "OUTSIDE-CANARY"),
            ] {
                let r = run_read(&c, path);
                assert!(!r.ok, "{} 不该读得到: {}", path, r.content);
                assert!(
                    !r.content.contains(canary),
                    "{} 泄露了内容: {}",
                    path,
                    r.content
                );
                assert!(r.error.unwrap_or_default().contains("受保护"), "{}", path);
            }
        }
        let _ = fs::remove_dir_all(&c.workspace);
        let _ = fs::remove_dir_all(&outside);
        crate::protected::clear_private();
    }

    /// `.env*` / id_rsa / *.key 这类单文件没有读取例外：工具读入口与
    /// checkpoint/index 共用同一份敏感名清单。
    #[test]
    fn fs_read_refuses_sensitive_file_names() {
        let _g = crate::protected::private_test_guard();
        crate::protected::clear_private();
        let c = boundary_ctx("sensitive");
        let ws = &c.workspace;
        for (path, canary) in [
            (".env", "ENV-CANARY"),
            (".env.local", "ENV-CANARY"),
            ("id_rsa", "KEY-CANARY"),
            ("server.key", "KEY-CANARY"),
            ("certs/deploy.pem", "KEY-CANARY"),
        ] {
            let p = ws.join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, format!("{}\n", canary)).unwrap();
            let r = run_read(&c, path);
            assert!(!r.ok, "{} 不该读得到: {}", path, r.content);
            assert!(
                !r.content.contains(canary),
                "{} 泄露了内容: {}",
                path,
                r.content
            );
        }
        // 普通文件不受牵连
        fs::write(ws.join("notes.txt"), "hello\n").unwrap();
        let r = run_read(&c, "notes.txt");
        assert!(r.ok, "{:?}", r.error);
        assert!(r.content.contains("hello"));
        // 别名按真实名字判：`looks-safe.txt -> .env`
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(ws.join(".env"), ws.join("looks-safe.txt")).unwrap();
            let r = run_read(&c, "looks-safe.txt");
            assert!(!r.ok, "别名绕过了敏感名判定: {}", r.content);
            assert!(!r.content.contains("ENV-CANARY"), "{}", r.content);
        }
        let _ = fs::remove_dir_all(&c.workspace);
        crate::protected::clear_private();
    }

    // ── 敏感名：所有读入口与写入口统一拒绝（二轮评审 N-P0-1 残余） ──

    fn run_tool(c: &Ctx, tool: &str, args: Vec<(&str, Json)>) -> ToolResult {
        (find(&registry(), tool).unwrap().run)(&Json::obj(args), c)
    }

    fn assert_no_leak(result: &ToolResult, needles: &[&str], what: &str) {
        for needle in needles {
            assert!(
                !result.content.contains(needle),
                "{} 泄露了 {}：{}",
                what,
                needle,
                result.content
            );
        }
    }

    /// `grep` 与无 grep 时的 `literal_search` 都不能成为 `fs_read` 之外的
    /// 第二个读入口：敏感文件既不进结果，`path=.env` 也要被拒。
    #[test]
    fn grep_and_literal_search_hide_sensitive_files() {
        let _g = crate::protected::private_test_guard();
        crate::protected::clear_private();
        let c = boundary_ctx("grep-sensitive");
        let ws = &c.workspace;
        fs::write(ws.join(".env"), "ENV-SEARCH-CANARY\n").unwrap();
        fs::write(ws.join("server.key"), "KEY-SEARCH-CANARY\n").unwrap();
        fs::create_dir_all(ws.join("certs")).unwrap();
        fs::write(ws.join("certs/deploy.pem"), "PEM-SEARCH-CANARY\n").unwrap();
        fs::write(ws.join("main.rs"), "fn hit() { /* SEARCH-CANARY */ }\n").unwrap();
        // 文件名里带 `:数字:` 的敏感扩展名（大写绕开 `--exclude=*.key` 的
        // 大小写敏感匹配）：结果行解析必须按候选路径判，不能只看第一个冒号。
        #[cfg(unix)]
        fs::write(ws.join("A:1:SERVER.KEY"), "AMBIG-SEARCH-CANARY\n").unwrap();

        let leaked = [
            ".env",
            "server.key",
            "deploy.pem",
            "SERVER.KEY",
            "ENV-SEARCH-CANARY",
            "KEY-SEARCH-CANARY",
            "PEM-SEARCH-CANARY",
            "AMBIG-SEARCH-CANARY",
        ];

        // 整体搜索：敏感文件被过滤，普通文件仍然返回。
        let r = run_tool(
            &c,
            "grep",
            vec![("pattern", Json::from("CANARY")), ("path", Json::from("."))],
        );
        assert!(r.ok, "{:?}", r.error);
        assert_no_leak(&r, &leaked, "grep");
        assert!(
            r.content.contains("main.rs"),
            "grep 丢了普通文件：{}",
            r.content
        );

        // 只出现在敏感文件里的串必须零命中。
        let r = run_tool(
            &c,
            "grep",
            vec![
                ("pattern", Json::from("ENV-SEARCH-CANARY")),
                ("path", Json::from(".")),
            ],
        );
        assert!(r.ok, "{:?}", r.error);
        assert_no_leak(&r, &["ENV-SEARCH-CANARY"], "grep");

        // 把敏感文件本身当搜索根：按真实名字拒绝，不是安静地返回空。
        let r = run_tool(
            &c,
            "grep",
            vec![
                ("pattern", Json::from("CANARY")),
                ("path", Json::from(".env")),
            ],
        );
        assert!(!r.ok, "grep(path=.env) 必须被拒绝：{}", r.content);
        assert_no_leak(&r, &["ENV-SEARCH-CANARY"], "grep(path=.env)");

        // 没有 grep 时的兜底实现同一档：普通文件返回，敏感文件不读。
        let body = literal_search(ws, ws, "CANARY", None, false, 100).unwrap();
        assert_no_leak(&ToolResult::ok(body.clone()), &leaked, "literal_search");
        assert!(
            body.contains("main.rs"),
            "literal_search 丢了普通文件：{}",
            body
        );
        let body = literal_search(ws, ws, "ENV-SEARCH-CANARY", None, false, 100).unwrap();
        assert!(
            !body.contains("ENV-SEARCH-CANARY"),
            "literal_search 泄露：{}",
            body
        );

        let _ = fs::remove_dir_all(&c.workspace);
        crate::protected::clear_private();
    }

    /// `fs_search` 与 `tree` 不列出敏感名；正常文件照旧可见。
    #[test]
    fn fs_search_and_tree_hide_sensitive_files() {
        let _g = crate::protected::private_test_guard();
        crate::protected::clear_private();
        let c = boundary_ctx("listing-sensitive");
        let ws = &c.workspace;
        fs::write(ws.join(".env"), "ENV-LIST-CANARY\n").unwrap();
        fs::write(ws.join("server.key"), "KEY-LIST-CANARY\n").unwrap();
        fs::write(ws.join("id_rsa"), "ID-LIST-CANARY\n").unwrap();
        fs::create_dir_all(ws.join("certs")).unwrap();
        fs::write(ws.join("certs/deploy.pem"), "PEM-LIST-CANARY\n").unwrap();
        fs::create_dir_all(ws.join("src")).unwrap();
        fs::write(ws.join("src/main.rs"), "fn main() {}\n").unwrap();

        let r = run_tool(
            &c,
            "fs_search",
            vec![("pattern", Json::from("LIST-CANARY"))],
        );
        assert!(r.ok, "{:?}", r.error);
        assert_no_leak(
            &r,
            &[".env", "server.key", "id_rsa", "deploy.pem", "LIST-CANARY"],
            "fs_search",
        );

        // 正常文件仍然能被搜到（过滤不是把搜索关掉）。
        let r = run_tool(&c, "fs_search", vec![("pattern", Json::from("fn main"))]);
        assert!(r.ok, "{:?}", r.error);
        assert!(r.content.contains("src/main.rs"), "{}", r.content);

        let r = run_tool(
            &c,
            "tree",
            vec![("path", Json::from(".")), ("depth", Json::from(3u64))],
        );
        assert!(r.ok, "{:?}", r.error);
        assert_no_leak(&r, &[".env", "server.key", "id_rsa", "deploy.pem"], "tree");
        assert!(
            r.content.contains("main.rs"),
            "tree 丢了普通文件：{}",
            r.content
        );

        // 把敏感文件当列目录的根：同样拒绝。
        let r = run_tool(&c, "tree", vec![("path", Json::from(".env"))]);
        assert!(!r.ok, "tree(path=.env) 必须被拒绝：{}", r.content);

        let _ = fs::remove_dir_all(&c.workspace);
        crate::protected::clear_private();
    }

    /// 写入口同样拒绝敏感名：`fs_write` / `fs_edit` / `patch` 都不能把密钥
    /// 写回或改掉；普通文件照旧可编辑。
    #[test]
    fn write_entries_refuse_sensitive_names() {
        let _g = crate::protected::private_test_guard();
        crate::protected::clear_private();
        let c = boundary_ctx("write-sensitive");
        let ws = &c.workspace;
        fs::write(ws.join(".env"), "ENV-WRITE-CANARY\n").unwrap();
        fs::write(ws.join("server.key"), "KEY-WRITE-CANARY\n").unwrap();
        fs::write(ws.join("notes.txt"), "safe\n").unwrap();

        for path in [".env", "server.key"] {
            let r = run_tool(
                &c,
                "fs_write",
                vec![
                    ("path", Json::from(path)),
                    ("content", Json::from("pwned\n")),
                ],
            );
            assert!(!r.ok, "fs_write({}) 必须拒绝：{}", path, r.content);
            let r = run_tool(
                &c,
                "fs_edit",
                vec![
                    ("path", Json::from(path)),
                    ("old", Json::from("CANARY")),
                    ("new", Json::from("pwned")),
                ],
            );
            assert!(!r.ok, "fs_edit({}) 必须拒绝：{}", path, r.content);
        }
        assert_eq!(
            fs::read_to_string(ws.join(".env")).unwrap(),
            "ENV-WRITE-CANARY\n",
            "敏感文件内容被改掉了"
        );
        assert_eq!(
            fs::read_to_string(ws.join("server.key")).unwrap(),
            "KEY-WRITE-CANARY\n",
            "敏感文件内容被改掉了"
        );

        // patch 是第三条写路径，同一条判定。
        let r = run_tool(
            &c,
            "patch",
            vec![
                ("path", Json::from(".env")),
                (
                    "diff",
                    Json::from("@@ -1 +1 @@\n-ENV-WRITE-CANARY\n+pwned\n"),
                ),
            ],
        );
        assert!(!r.ok, "patch(.env) 必须拒绝：{}", r.content);

        // 正常文件不受牵连。
        let r = run_tool(
            &c,
            "fs_edit",
            vec![
                ("path", Json::from("notes.txt")),
                ("old", Json::from("safe")),
                ("new", Json::from("ok")),
            ],
        );
        assert!(r.ok, "{:?}", r.error);
        assert_eq!(fs::read_to_string(ws.join("notes.txt")).unwrap(), "ok\n");

        let _ = fs::remove_dir_all(&c.workspace);
        crate::protected::clear_private();
    }

    /// 不能只靠字面名：`notes.txt -> .env` 在每个入口都按真实名字隐藏/拒绝。
    #[test]
    fn symlink_alias_to_sensitive_is_hidden_everywhere() {
        let _g = crate::protected::private_test_guard();
        crate::protected::clear_private();
        let c = boundary_ctx("alias-sensitive");
        let ws = &c.workspace;
        fs::write(ws.join(".env"), "ENV-ALIAS-CANARY\n").unwrap();
        fs::write(ws.join("main.rs"), "fn main() {}\n").unwrap();

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(ws.join(".env"), ws.join("notes.txt")).unwrap();

            // grep 不列别名、不读它的内容；直接把别名当 path 也要拒绝。
            let r = run_tool(
                &c,
                "grep",
                vec![
                    ("pattern", Json::from("ENV-ALIAS-CANARY")),
                    ("path", Json::from(".")),
                ],
            );
            assert!(r.ok, "{:?}", r.error);
            assert_no_leak(&r, &["notes.txt", "ENV-ALIAS-CANARY"], "grep(别名)");
            let r = run_tool(
                &c,
                "grep",
                vec![
                    ("pattern", Json::from("ENV-ALIAS-CANARY")),
                    ("path", Json::from("notes.txt")),
                ],
            );
            assert!(!r.ok, "grep(path=别名) 必须拒绝：{}", r.content);

            // literal_search 的 walk 同样按真实名字跳过。
            let body = literal_search(ws, ws, "ENV-ALIAS-CANARY", None, false, 100).unwrap();
            assert!(
                !body.contains("ENV-ALIAS-CANARY") && !body.contains("notes.txt"),
                "literal_search 泄露了别名：{}",
                body
            );

            // fs_search / tree 不列出别名。
            let r = run_tool(
                &c,
                "fs_search",
                vec![("pattern", Json::from("ENV-ALIAS-CANARY"))],
            );
            assert_no_leak(&r, &["notes.txt", "ENV-ALIAS-CANARY"], "fs_search(别名)");
            let r = run_tool(
                &c,
                "tree",
                vec![("path", Json::from(".")), ("depth", Json::from(2u64))],
            );
            assert_no_leak(&r, &["notes.txt", ".env"], "tree(别名)");

            // 写入口按真实名字拒绝：别名既不能改掉 `.env`，也不能把内容写回去。
            let r = run_tool(
                &c,
                "fs_edit",
                vec![
                    ("path", Json::from("notes.txt")),
                    ("old", Json::from("ENV-ALIAS-CANARY")),
                    ("new", Json::from("pwned")),
                ],
            );
            assert!(!r.ok, "fs_edit(别名) 必须拒绝：{}", r.content);
            let r = run_tool(
                &c,
                "fs_write",
                vec![
                    ("path", Json::from("notes.txt")),
                    ("content", Json::from("pwned\n")),
                ],
            );
            assert!(!r.ok, "fs_write(别名) 必须拒绝：{}", r.content);
            assert_eq!(
                fs::read_to_string(ws.join(".env")).unwrap(),
                "ENV-ALIAS-CANARY\n",
                "通过软链别名改掉了敏感文件"
            );
        }

        let _ = fs::remove_dir_all(&c.workspace);
        crate::protected::clear_private();
    }
}
// ── 新增工具的实现 ──────────────────────────────────────────────

/// `grep -n` 的一行能不能返回。
///
/// 不能按第一个 `:` 切：Windows 盘符（`C:\...`）本身带冒号，文件名里也可能
/// 带 `:数字:`。所以把每个「冒号 + 数字 + 冒号」之前的片段都当候选路径，
/// **任何一个**候选命中敏感/隐私判定就丢弃整行；完全认不出路径也丢弃
/// （fail closed：宁可少一行结果，也不把没判过的路径放出去）。
fn grep_line_is_hidden(workspace: &Path, line: &str) -> bool {
    let mut saw_path = false;
    let mut start = 0;
    while let Some(pos) = line[start..].find(':') {
        let at = start + pos;
        let rest = &line[at + 1..];
        let digits = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits > 0 && rest.as_bytes().get(digits) == Some(&b':') {
            let p = &line[..at];
            if !p.is_empty() {
                saw_path = true;
                let target = if Path::new(p).is_absolute() {
                    PathBuf::from(p)
                } else {
                    workspace.join(p)
                };
                if is_sensitive_or_private(workspace, &target) {
                    return true;
                }
            }
        }
        start = at + 1;
    }
    !saw_path
}

fn run_grep(args: &Json, ctx: &Ctx) -> ToolResult {
    let pattern = args.str_at("pattern").unwrap_or("");
    if pattern.is_empty() {
        return ToolResult::err("grep 需要 pattern");
    }
    let path = args.str_at("path").unwrap_or(".");
    let root = ctx.resolve(path);
    // `grep(path="secrets")` 的效果目标是 `<ws>/secrets` 目录本身；策略层
    // 现在也会拒，但工具自身再挡一次：直接调用 run 的代码不经过策略层。
    // 真实路径检查挡住 `alias -> secrets` 这类符号链接别名；敏感单文件
    // （`.env`、私钥）同样在这里拒绝，grep 不能成为绕过 `fs_read` 的第二个读入口。
    if is_sensitive_or_private(&ctx.workspace, &root) {
        return ToolResult::err(protected_error(&root));
    }
    let include = args.str_at("include");
    let max_hits = args.u64_at("maxHits").unwrap_or(200).min(1000);

    // 用系统 GNU grep：支持 POSIX ERE 正则，零依赖。找不到就退化成字面匹配。
    let mut cmd = std::process::Command::new("grep");
    // `-H`：单文件路径时 GNU grep 默认不输出文件名（只有 `5:...`），
    // grep_line_is_hidden 认不出路径会 fail-closed，整行被误丢。
    cmd.arg("-rHn").arg("--binary-files=without-match");
    // 受保护目录的清单只有一份（`.ui` / `.git` / `secrets` 都在里面）；
    // `--exclude-dir` 只对递归发现的目录生效，所以上面还要单独检查
    // path 指向目录本身的调用。
    for dir in private_dir_names() {
        cmd.arg(format!("--exclude-dir={}", dir));
    }
    // 敏感单文件没有 `--exclude-dir` 可用：先按 glob 在**读取前**粗筛，
    // 结果行再按真实路径过滤（大小写变体与 `notes.txt -> .env` 只能在那里判）。
    for pat in crate::protected::sensitive_file_globs() {
        cmd.arg(format!("--exclude={}", pat));
    }
    if args.bool_at("ignoreCase") == Some(true) {
        cmd.arg("-i");
    }
    if let Some(glob) = include {
        cmd.arg(format!("--include={}", glob));
    }
    cmd.arg("--").arg(pattern).arg(path);
    cmd.current_dir(&ctx.workspace);
    cmd.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    if ctx.sandbox.fs {
        if let Err(e) = crate::exec::apply_linux_sandbox(&mut cmd, &ctx.workspace, &ctx.sandbox) {
            return ToolResult::err(format!("grep 沙箱不可用: {}", e));
        }
    }
    if ctx.env_scrub {
        crate::exec::scrub_env(&mut cmd);
    }
    crate::exec::isolate_group(&mut cmd);

    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => {
            return match literal_search(
                &ctx.workspace,
                &root,
                pattern,
                include,
                args.bool_at("ignoreCase") == Some(true),
                max_hits as usize,
            ) {
                Ok(body) => {
                    ToolResult::ok(format!(
                        "（本机没有外部 grep，已使用内置字面搜索；不是正则，工具仍可用）\n{}",
                        body
                    ))
                }
                Err(e) => ToolResult::err(e),
            }
        }
    };
    let out = crate::exec::wait_capped(
        child,
        Duration::from_secs(20),
        crate::exec::MAX_CHILD_CAPTURE,
    );
    if out.timed_out {
        return ToolResult::err("grep 超时（20s），已终止");
    }
    let code = out.status.as_ref().and_then(|s| s.code());
    // 读侧沙箱会把敏感文件遮成 000；GNU grep 递归碰到它们时可能边输出正常
    // 命中边返回 2。只有**目录递归**且 stderr 全部是 Permission denied 才按
    // 部分结果处理；单文件路径被拒是真实故障，不能折成“无匹配”。
    let masked_permission_denied = code == Some(2)
        && root.is_dir()
        && !out.stderr.is_empty()
        && out
            .stderr
            .lines()
            .all(|line| line.contains("Permission denied"));
    if code == Some(0) || code == Some(1) || masked_permission_denied {
        let text = &out.stdout;
        // `--exclude-dir` 只认名字：多段（`vendor/keys`）与绝对声明它排不掉。
        // 结果行按真实路径再判一次，否则"清单里加了目录，grep 照样把它捞出来"
        // ——边界必须取决于清单，不取决于哪条命令更快。
        let mut lines: Vec<&str> = text
            .lines()
            .filter(|l| !grep_line_is_hidden(&ctx.workspace, l))
            .collect();
        let total = lines.len();
        if total == 0 {
            return ToolResult::ok("（无匹配）");
        }
        let truncated = total > max_hits as usize;
        if truncated {
            lines.truncate(max_hits as usize);
        }
        let mut body = lines.join("\n");
        if truncated {
            body.push_str(&format!("\n…（共 {} 行，已截断到 {}）", total, max_hits));
        }
        ToolResult::ok(body)
    } else {
        ToolResult::err(format!(
            "grep 失败（退出码 {:?}）：{}",
            code,
            out.stderr.trim()
        ))
    }
}

/// 没有 grep 时的兜底：逐文件做字面匹配（不是正则，结果里会注明）。
fn literal_search(
    workspace: &Path,
    root: &Path,
    pattern: &str,
    include: Option<&str>,
    ignore_case: bool,
    max_hits: usize,
) -> Result<String, String> {
    if is_sensitive_or_private(workspace, root) {
        return Err(protected_error(root));
    }
    let needle = if ignore_case {
        pattern.to_lowercase()
    } else {
        pattern.to_string()
    };
    let mut hits: Vec<String> = Vec::new();
    fn walk(
        workspace: &Path,
        dir: &Path,
        needle: &str,
        ignore_case: bool,
        include: Option<&str>,
        hits: &mut Vec<String>,
        max: usize,
    ) {
        if hits.len() >= max {
            return;
        }
        let rd = match std::fs::read_dir(dir) {
            Ok(r) => r,
            Err(_) => return,
        };
        for e in rd.flatten() {
            if hits.len() >= max {
                return;
            }
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if private_subtree(workspace, &p, &name)
                || matches!(name.as_str(), "target" | "node_modules")
            {
                continue;
            }
            // 和 fs_search 的 walk 一样：跟随链接之前先看真实目标。
            let is_symlink = e.file_type().map(|t| t.is_symlink()).unwrap_or(false);
            if is_symlink && !symlink_target_is_safe(workspace, &p) {
                continue;
            }
            if p.is_dir() {
                walk(workspace, &p, needle, ignore_case, include, hits, max);
                continue;
            }
            if let Some(glob) = include {
                let suffix = glob.trim_start_matches('*');
                if !name.ends_with(suffix) {
                    continue;
                }
            }
            let meta = match std::fs::metadata(&p) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if meta.len() > 2 * 1024 * 1024 {
                continue;
            }
            let text = match std::fs::read_to_string(&p) {
                Ok(t) => t,
                Err(_) => continue,
            };
            for (i, line) in text.lines().enumerate() {
                let hay = if ignore_case {
                    line.to_lowercase()
                } else {
                    line.to_string()
                };
                if hay.contains(needle) {
                    hits.push(format!("{}:{}:{}", p.display(), i + 1, line.trim_end()));
                    if hits.len() >= max {
                        return;
                    }
                }
            }
        }
    }
    // 单文件路径不能走 walk（read_dir(file) 必失败，等于静默无匹配）。
    if root.is_file() {
        if let Ok(text) = std::fs::read_to_string(root) {
            for (i, line) in text.lines().enumerate() {
                let hay = if ignore_case {
                    line.to_lowercase()
                } else {
                    line.to_string()
                };
                if hay.contains(&needle) {
                    hits.push(format!("{}:{}:{}", root.display(), i + 1, line.trim_end()));
                    if hits.len() >= max_hits {
                        break;
                    }
                }
            }
        }
    } else {
        walk(
            workspace,
            root,
            &needle,
            ignore_case,
            include,
            &mut hits,
            max_hits,
        );
    }
    if hits.is_empty() {
        Ok("（无匹配）".to_string())
    } else {
        Ok(hits.join("\n"))
    }
}

/// 应用一个 unified diff：按 @@ 块逐段定位「旧行序列」，替换成「新行序列」。
fn run_patch(args: &Json, ctx: &Ctx) -> ToolResult {
    let rel = args.str_at("path").unwrap_or("");
    let diff = args.str_at("diff").unwrap_or("");
    if rel.is_empty() || diff.is_empty() {
        return ToolResult::err("patch 需要 path 与 diff");
    }
    let path = ctx.resolve(rel);
    // patch 既读又写，必须按写入口挡住 `.git`/`.ui`/`secrets` 及其符号链接别名。
    if blocked_write(ctx, &path) {
        return ToolResult::err(protected_error(&path));
    }
    let raw = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => return ToolResult::err(format!("读不到 {}: {}", rel, e)),
    };
    // Windows 的文件常带 BOM（PowerShell 的 Set-Content 就会加）。
    // 不剥掉它，diff 的第一行永远匹配不上——这是实机才发现的问题。
    let had_bom = raw.starts_with('\u{feff}');
    let original = raw.strip_prefix('\u{feff}').unwrap_or(&raw).to_string();
    match apply_unified(&original, diff) {
        Ok(updated) => {
            let to_write = if had_bom {
                format!("\u{feff}{}", updated)
            } else {
                updated.clone()
            };
            if let Err(e) = std::fs::write(&path, &to_write) {
                return ToolResult::err(format!("写回失败: {}", e));
            }
            ToolResult::ok(format!(
                "已应用 diff：{} → {} 字节{}",
                original.len(),
                updated.len(),
                if had_bom { "（保留 BOM）" } else { "" }
            ))
        }
        Err(e) => ToolResult::err(e),
    }
}

pub fn apply_unified(original: &str, diff: &str) -> Result<String, String> {
    // Windows 的文件多半是 CRLF；diff 一般是 LF。
    // 先统一成 LF 比对，成功后再按原文件的换行风格还原——否则补丁永远匹配不上。
    let crlf = original.contains("\r\n");
    let normalized: String = original.replace("\r\n", "\n");
    let mut out: Vec<String> = normalized.lines().map(str::to_string).collect();
    let diff_lines: Vec<&str> = diff.lines().collect();
    let mut i = 0usize;
    let mut hunks = 0usize;

    while i < diff_lines.len() {
        let line = diff_lines[i];
        if !line.starts_with("@@") {
            i += 1;
            continue;
        }
        hunks += 1;
        i += 1;
        // 收集这一块的上下文/删除/新增
        let mut old_seq: Vec<String> = Vec::new();
        let mut new_seq: Vec<String> = Vec::new();
        while i < diff_lines.len() && !diff_lines[i].starts_with("@@") {
            let l = diff_lines[i];
            if l.starts_with("---") || l.starts_with("+++") {
                i += 1;
                continue;
            }
            let (tag, rest) = match l.chars().next() {
                Some(c) => (c, &l[1..]),
                None => {
                    i += 1;
                    continue;
                }
            };
            match tag {
                ' ' => {
                    old_seq.push(rest.to_string());
                    new_seq.push(rest.to_string());
                }
                '-' => old_seq.push(rest.to_string()),
                '+' => new_seq.push(rest.to_string()),
                '\\' => {} // "\ No newline at end of file"
                _ => {
                    // 块结束（别的内容）
                    break;
                }
            }
            i += 1;
        }

        // 在原文里找 old_seq（从当前位置起）
        let found = if old_seq.is_empty() {
            None
        } else {
            (0..out.len()).find(|&start| {
                start + old_seq.len() <= out.len()
                    && out[start..start + old_seq.len()]
                        .iter()
                        .zip(&old_seq)
                        .all(|(a, b)| a == b)
            })
        };
        match found {
            Some(start) => {
                let end = start + old_seq.len();
                out.splice(start..end, new_seq.clone());
            }
            None => {
                return Err(format!(
                    "第 {} 个 @@ 块在原文里找不到对应内容（上下文不匹配）",
                    hunks
                ))
            }
        }
    }
    if hunks == 0 {
        return Err("diff 里没有 @@ 块".to_string());
    }
    let mut text = out.join("\n");
    if normalized.ends_with('\n') {
        text.push('\n');
    }
    // 还原原来的换行风格
    if crlf {
        text = text.replace('\n', "\r\n");
    }
    Ok(text)
}

fn run_todo(args: &Json, ctx: &Ctx) -> ToolResult {
    let path = ctx.workspace.join(".ui").join("todos.json");
    let mut items: Vec<Json> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| crate::json::parse(&t).ok())
        .and_then(|v| v.arr_at("todos").cloned())
        .unwrap_or_default();

    match args.str_at("action").unwrap_or("list") {
        "add" => {
            let text = args.str_at("text").unwrap_or("");
            if text.is_empty() {
                return ToolResult::err("add 需要 text");
            }
            items.push(Json::obj(vec![
                ("text", Json::from(text)),
                ("done", Json::Bool(false)),
            ]));
        }
        "done" => {
            let idx = args.u64_at("index").unwrap_or(0) as usize;
            if idx == 0 || idx > items.len() {
                return ToolResult::err(format!("index 超出范围（1..{}）", items.len()));
            }
            items[idx - 1].set("done", Json::Bool(true));
        }
        "list" => {}
        other => return ToolResult::err(format!("不认识的动作 {}", other)),
    }

    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let doc = Json::obj(vec![("todos", Json::Arr(items.clone()))]);
    if let Err(e) = std::fs::write(&path, doc.to_pretty()) {
        return ToolResult::err(format!("写 todo 失败: {}", e));
    }
    let mut out = String::new();
    for (i, it) in items.iter().enumerate() {
        let mark = if it.bool_at("done") == Some(true) {
            "x"
        } else {
            " "
        };
        out.push_str(&format!(
            "{}. [{}] {}\n",
            i + 1,
            mark,
            it.str_at("text").unwrap_or("")
        ));
    }
    if out.is_empty() {
        out.push_str("（清单是空的）");
    }
    ToolResult::ok(out.trim_end().to_string())
}

fn run_tree(args: &Json, ctx: &Ctx) -> ToolResult {
    let rel = args.str_at("path").unwrap_or(".");
    let root = ctx.resolve(rel);
    if is_sensitive_or_private(&ctx.workspace, &root) {
        return ToolResult::err(protected_error(&root));
    }
    let depth = args.u64_at("depth").unwrap_or(2).min(6) as usize;
    let max_entries = args.u64_at("maxEntries").unwrap_or(200).min(2000) as usize;
    let mut lines: Vec<String> = Vec::new();

    fn walk(
        workspace: &Path,
        dir: &Path,
        prefix: &str,
        level: usize,
        depth: usize,
        max: usize,
        out: &mut Vec<String>,
    ) {
        if level > depth || out.len() >= max {
            return;
        }
        let rd = match std::fs::read_dir(dir) {
            Ok(r) => r,
            Err(_) => return,
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            if out.len() >= max {
                out.push(format!("{}…（已截断）", prefix));
                return;
            }
            let name = e.file_name().to_string_lossy().to_string();
            let p = e.path();
            if private_subtree(workspace, &p, &name)
                || matches!(name.as_str(), "target" | "node_modules" | "dist")
            {
                continue;
            }
            let is_symlink = e.file_type().map(|t| t.is_symlink()).unwrap_or(false);
            let is_dir = p.is_dir();
            out.push(format!(
                "{}{}{}",
                prefix,
                name,
                if is_dir { "/" } else { "" }
            ));
            if is_dir {
                // 符号链接指向工作区外/受保护目录时只列名字，不进去。
                if !is_symlink || symlink_target_is_safe(workspace, &p) {
                    walk(
                        workspace,
                        &p,
                        &format!("{}  ", prefix),
                        level + 1,
                        depth,
                        max,
                        out,
                    );
                }
            }
        }
    }
    walk(&ctx.workspace, &root, "", 0, depth, max_entries, &mut lines);
    if lines.is_empty() {
        return ToolResult::ok("（空目录）");
    }
    ToolResult::ok(lines.join("\n"))
}

fn run_mv(args: &Json, ctx: &Ctx) -> ToolResult {
    let from = ctx.resolve(args.str_at("from").unwrap_or(""));
    let to = ctx.resolve(args.str_at("to").unwrap_or(""));
    if !from.starts_with(&ctx.workspace) || !to.starts_with(&ctx.workspace) {
        return ToolResult::err("源和目标都必须在工作区内");
    }
    if blocked_write(ctx, &from) || blocked_write(ctx, &to) {
        return ToolResult::err("源或目标落在受保护目录（含符号链接别名）");
    }
    if !from.exists() {
        return ToolResult::err(format!("源不存在: {}", from.display()));
    }
    if let Some(dir) = to.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match std::fs::rename(&from, &to) {
        Ok(_) => ToolResult::ok(format!("{} → {}", from.display(), to.display())),
        Err(e) => ToolResult::err(format!("移动失败: {}", e)),
    }
}
