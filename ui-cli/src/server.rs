//! 零依赖的本地 Web 用户端：一个页面、一条 SSE 事件流、一个审批回执口。
//!
//! 为什么要自己写 HTTP：内核零依赖是硬约束（构建环境不可靠）。这里的解析器只认
//! 「请求行 + 头 + Content-Length 正文」，够用一个聊天页面，也就一屏代码。

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

use ui_core::agent::{ApprovalRequest, ApprovalResponse, ApprovalScope, Hooks};
use ui_core::json::{self, Json};
use ui_core::prompt::Snapshot;

use ui_core::tools::ToolResult;
use ui_core::{Agent, AgentError, Decision};

use crate::providers;

const CHAT_HTML: &str = include_str!("../assets/chat.html");
const ADMIN_HTML: &str = include_str!("../assets/admin.html");
const BG_DARK: &[u8] = include_bytes!("../assets/bg-dark.jpg");
const BG_LIGHT: &[u8] = include_bytes!("../assets/bg-light.jpg");
const APP_HTML: &str = include_str!("../assets/web/app.html");
const APP_CSS: &str = include_str!("../assets/web/app.css");
const APP_JS: &str = include_str!("../assets/web/app.js");

/// 请求体上限：本地页面只会发一小段 JSON。
/// 不设限时 `Content-Length: 9999999999` 会直接按声明值分配内存，本机任意程序
/// 都能把 Web 进程打爆；超过这个值一律 413，并且不读正文。
const MAX_BODY: usize = 4 * 1024 * 1024;

/// 一个排队或正在跑的任务。
///
/// 令牌跟着任务走，不跟着 worker 走：在队列里就能被取消，取消也只影响
/// 这一个任务——上一任务留下的「已取消」绝不能顺到下一任务头上。
#[derive(Clone)]
struct WebTask {
    id: String,
    text: String,
    session: String,
    cancel: ui_core::Cancel,
}

/// 等待浏览器回答的一次审批。
///
/// 三个字段都是必需的：`approval_id` 让回答能指名道姓，`call_id` 让页面
/// 能把回执对到正确的调用上（一个审批对应一次调用），`tx` 是唤醒内核的通道。
struct PendingApproval {
    approval_id: String,
    call_id: String,
    tx: Sender<ApprovalResponse>,
}

#[derive(Default)]
struct Hub {
    /// 已广播的事件（序号 + JSON 行），新连接用 `?since=` 补齐，重连不重复
    log: Mutex<Vec<(u64, String)>>,
    /// 所有 Hub 外发正文共用的跨事件脱敏状态；助手、工具摘要、工具全文
    /// 不能各用一份，否则秘密可以拆在两个出口之间还原。不按任务重置。
    redaction_stream: Mutex<ui_core::secrets::StreamRedactor>,
    /// 与活动流对应的日志路径；补记可以单独切 Agent，不能误导 Hub 保存状态。
    redaction_path: Mutex<Option<std::path::PathBuf>>,
    /// 离开会话时保存的 Hub 流状态，按真实日志路径恢复；同时保存它对应的
    /// Journal 位置，防止旧快照覆盖其他进程随后写入的威胁状态。
    redaction_streams: Mutex<
        std::collections::HashMap<
            std::path::PathBuf,
            (ui_core::secrets::StreamRedactor, u64, String),
        >,
    >,
    /// 串行化“推进脱敏流 + 标记会话 + 发布”与整段会话切换。单独锁 stream/session
    /// 不够：切换可能先克隆旧状态，并发 push 随后更新真实流，最后被旧快照覆盖。
    redaction_lock: Mutex<()>,
    /// 事件序号
    seq: std::sync::atomic::AtomicU64,
    /// 当前 log 里最早还保留的 seq；客户端 since 更旧时明确告知丢了窗口
    min_seq: std::sync::atomic::AtomicU64,
    /// 进程启动标识：客户端重连时据此发现服务端已经重启、seq 从 0 重来
    epoch: u64,
    /// 每个 SSE 连接一个发送端
    subs: Mutex<Vec<Sender<String>>>,
    /// 等待浏览器回答的审批
    approval: Mutex<Option<PendingApproval>>,
    /// 正在跑的任务（None = 空闲）
    active: Mutex<Option<WebTask>>,
    /// 排队中、worker 还没取走的任务
    queue: Mutex<Vec<WebTask>>,
    /// 排队期间被撤掉的任务（id + 原文 + 原会话）：日志只能由 worker 单点写，
    /// HTTP 线程把账放在这儿，worker 下一次醒来时补上 `turn/skipped`。
    skipped: Mutex<Vec<(String, String, String)>>,
    /// 任务序号：给页面一个能贴住「停止哪个」的稳定 ID
    task_seq: std::sync::atomic::AtomicU64,
    /// 工具的完整输出（页面上点开再看）：按调用序号存
    tools: Mutex<Vec<Json>>,
    /// tools 被裁剪后，第一条对应的全局 id
    tool_base: Mutex<u64>,
    /// 启动检查结果：开机界面照它逐条点亮（真实结果，不是定时器）
    ready: Mutex<Option<Json>>,
    /// 是否播放开机动画（后台/脚本里关掉）
    splash: AtomicBool,
    /// 当前模式：页面切换后下一轮生效（只改严格度，不改日志格式）
    mode: Mutex<ui_core::Mode>,
    /// 下一轮的最大步数覆盖；None = 使用启动参数
    run_max_steps: Mutex<Option<usize>>,
    /// 启动时的 max_steps / require_write / provider，用于 null / 0 恢复基线。
    max_steps_base: Mutex<usize>,
    require_write_base: Mutex<bool>,
    provider_base: Mutex<Option<String>>,
    /// 启动时捕获的完整工具集（含插件/MCP），用于每轮恢复后再过滤。
    tools_base: Mutex<Vec<ui_core::tools::Tool>>,
    /// 下一轮的工具白名单；None = 全部工具（启动时的基线）
    run_tools: Mutex<Option<Vec<String>>>,
    /// 下一轮的 provider 名称；None = 保持当前模型
    run_provider: Mutex<Option<String>>,
    /// 下一轮是否强制至少一次成功写入；None = 保持启动参数
    run_require_write: Mutex<Option<bool>>,
    /// 当前会话名
    session: Mutex<String>,
    /// 待切换的会话：worker 在下一轮开始前应用
    pending_session: Mutex<Option<String>>,
    /// 工作区（会话文件按它解析）
    workspace: std::path::PathBuf,
    /// 可选项目根目录；设置后项目选择器只能打开该目录下的项目。
    project_root: Option<std::path::PathBuf>,
    /// 实验包目录（默认 <workspace>/experiments）
    bundles: std::path::PathBuf,
    /// 访问令牌（空 = 不校验）
    token: String,
    /// 由项目选择器派生的子服务；限制数量并在 Hub 析构时回收。
    project_children: Mutex<Vec<std::process::Child>>,
    /// 「跑一次」要执行的命令（None = 没有配置，按钮禁用）
    bench: Option<String>,
    lab_busy: AtomicBool,
    busy: AtomicBool,
    /// 只信任这个对端注入的 X-UI-* 身份头；None = 本地单用户模式。
    trusted_proxy: Option<String>,
    /// 受信代理共享密钥：请求必须带 `X-UI-Proxy-Secret` 且与之相等。
    ///
    /// 没有它，`--trusted-proxy loopback` 信任的其实是"任意本机进程"——
    /// 同一台机器上的其它程序只要伪造 `X-UI-User/X-UI-Roles` 就能拿到 operator。
    /// None / 空串一律拒绝（fail closed），绝不退回"只看源地址"的旧行为。
    trusted_proxy_secret: Option<String>,
    /// 可选：审计导出 HMAC 密钥。为空时仍导出 sha256，但不声称可认证。
    audit_hmac_key: Option<String>,
    /// 可选：密钥标识，给外部验证方做轮换选择。
    audit_key_id: Option<String>,
    /// `.ui/rbac.json` 的内存态。启动时加载；损坏时 `Invalid`，所有管理面请求
    /// fail closed（503），绝不静默退回默认矩阵。
    rbac: Mutex<RbacConfig>,
    /// `.ui/users.json` 的内存态（不存在时 = 回退 rbac.json 的用户映射）。
    /// 与 rbac 同构：损坏 fail closed；停用用户整条请求 403。
    users: Mutex<UsersConfig>,
    /// 管理面写操作专用串行锁。
    ///
    /// 角色/用户更新都是「读当前配置 → 校验 → 落盘 → 换内存 → 写审计」的
    /// 读-改-写事务。只靠 `rbac` / `users` 各自的锁保护单次读写不够：两个请求
    /// 可以同时读到旧快照，后落盘者把先落盘者的更新整份覆盖掉。这里用一把
    /// **独立**的写锁把整段事务串起来，且绝不在持有 `rbac` 锁时再取它——
    /// 读请求只短暂碰 `rbac/users`，不会被落盘或审计的 IO 挡住。
    admin_write: Mutex<()>,
}

impl Drop for Hub {
    fn drop(&mut self) {
        if let Ok(mut children) = self.project_children.lock() {
            for child in children.iter_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Actor {
    id: String,
    roles: Vec<String>,
    /// `.ui/users.json` 里 `disabled: true`：身份本身有效（代理密钥/来源都对），
    /// 但账号被停用。这不是"降成 viewer"，而是整条请求 403。
    disabled: bool,
}

/// 一个角色在三个能力上的取值。矩阵是唯一的权限来源：
/// 硬编码的 `matches!(role, "owner" | ...)` 已经删掉，避免文件和代码各说一套。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RolePerms {
    write: bool,
    audit: bool,
    manage: bool,
}

/// 解析后的 `.ui/rbac.json`。`BTreeMap` 让 GET 输出和落盘顺序稳定。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Rbac {
    roles: std::collections::BTreeMap<String, RolePerms>,
    users: std::collections::BTreeMap<String, String>,
}

impl Rbac {
    /// 文件不存在时的内置矩阵：与 M6 文档一致，也是旧硬编码行为。
    fn default_matrix() -> Rbac {
        let mut roles = std::collections::BTreeMap::new();
        roles.insert("viewer".into(), RolePerms::default());
        roles.insert(
            "operator".into(),
            RolePerms {
                write: true,
                audit: false,
                manage: false,
            },
        );
        roles.insert(
            "auditor".into(),
            RolePerms {
                write: false,
                audit: true,
                manage: false,
            },
        );
        roles.insert(
            "admin".into(),
            RolePerms {
                write: true,
                audit: true,
                manage: true,
            },
        );
        roles.insert(
            "owner".into(),
            RolePerms {
                write: true,
                audit: true,
                manage: true,
            },
        );
        Rbac {
            roles,
            users: std::collections::BTreeMap::new(),
        }
    }

    fn to_json(&self) -> Json {
        let roles = self
            .roles
            .iter()
            .map(|(name, p)| {
                (
                    name.clone(),
                    Json::obj(vec![
                        ("write", Json::Bool(p.write)),
                        ("audit", Json::Bool(p.audit)),
                        ("manage", Json::Bool(p.manage)),
                    ]),
                )
            })
            .collect();
        let users = self
            .users
            .iter()
            .map(|(id, role)| (id.clone(), Json::from(role.as_str())))
            .collect();
        Json::obj(vec![
            ("roles", Json::Obj(roles)),
            ("users", Json::Obj(users)),
        ])
    }

    fn from_json(value: &Json) -> Result<Rbac, String> {
        let Json::Obj(fields) = value else {
            return Err("顶层必须是 JSON 对象".to_string());
        };
        if let Some((key, _)) = fields.iter().find(|(k, _)| k != "roles" && k != "users") {
            return Err(format!("未知顶层字段 {}（只允许 roles/users）", key));
        }
        let roles_json = fields
            .iter()
            .find(|(k, _)| k == "roles")
            .map(|(_, v)| v)
            .ok_or("缺少 roles 对象")?;
        let Json::Obj(role_items) = roles_json else {
            return Err("roles 必须是对象".to_string());
        };
        let roles = parse_roles(role_items)?;
        if roles.is_empty() {
            return Err("roles 不能为空：至少保留 owner".to_string());
        }
        let mut users = std::collections::BTreeMap::new();
        if let Some((_, users_json)) = fields.iter().find(|(k, _)| k == "users") {
            let Json::Obj(user_items) = users_json else {
                return Err("users 必须是对象".to_string());
            };
            for (raw_id, raw_role) in user_items {
                let id = raw_id.trim();
                if !valid_user_id(id) {
                    return Err(format!("非法用户 id: {:?}", raw_id));
                }
                let role = raw_role
                    .as_str()
                    .map(str::trim)
                    .filter(|r| !r.is_empty())
                    .ok_or_else(|| format!("用户 {} 的角色必须是非空字符串", id))?
                    .to_ascii_lowercase();
                if !roles.contains_key(&role) {
                    return Err(format!("用户 {} 映射到未知角色 {}", id, role));
                }
                if users.insert(id.to_string(), role).is_some() {
                    return Err(format!("重复的用户 id: {}", id));
                }
            }
        }
        Ok(Rbac { roles, users })
    }
}

/// 配置状态单独建模：`Invalid` 不是"当作默认矩阵"，而是整条请求 fail closed。
#[derive(Clone, Debug)]
enum RbacConfig {
    Valid(Rbac),
    Invalid(String),
}

impl Default for RbacConfig {
    fn default() -> Self {
        RbacConfig::Valid(Rbac::default_matrix())
    }
}

/// `.ui/users.json` 的一条记录。
///
/// 为什么用户存储不并进 `rbac.json`：角色矩阵是"规则"，用户是"数据"；两者
/// 变更权限也不同（owner vs manage）。分开之后，改矩阵不会重写整份用户表，
/// 也就不会把停用状态、显示名这类字段在一次矩阵保存里丢掉。
#[derive(Clone, Debug, PartialEq, Eq)]
struct UserRecord {
    id: String,
    role: String,
    disabled: bool,
    display: Option<String>,
}

/// 用户映射的来源。`users.json` 存在时它是**唯一**事实；只有它不存在时才回退
/// 到 M6 旧格式 `.ui/rbac.json` 的 `users` 映射。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UsersSource {
    File,
    LegacyRbac,
}

impl UsersSource {
    fn label(self) -> &'static str {
        match self {
            UsersSource::File => ".ui/users.json",
            UsersSource::LegacyRbac => ".ui/rbac.json#users",
        }
    }
}

#[derive(Clone, Debug)]
struct UsersStore {
    source: UsersSource,
    /// 只有 `source == File` 时才有内容；Legacy 下实时读 `Rbac::users`，
    /// 这样旧的 `rbac.json` 手改后仍按"文件即事实"生效。
    users: std::collections::BTreeMap<String, UserRecord>,
}

impl Default for UsersStore {
    fn default() -> Self {
        UsersStore {
            source: UsersSource::LegacyRbac,
            users: std::collections::BTreeMap::new(),
        }
    }
}

impl UsersStore {
    fn from_json(value: &Json, rbac: &Rbac) -> Result<UsersStore, String> {
        let Json::Obj(fields) = value else {
            return Err("顶层必须是 {\"users\": [...]} 对象".to_string());
        };
        if let Some((key, _)) = fields.iter().find(|(k, _)| k != "users") {
            return Err(format!("未知顶层字段 {}（只允许 users）", key));
        }
        let list = fields
            .iter()
            .find(|(k, _)| k == "users")
            .map(|(_, v)| v)
            .ok_or("缺少 users 数组")?;
        let Json::Arr(items) = list else {
            return Err("users 必须是数组".to_string());
        };
        let mut users = std::collections::BTreeMap::new();
        for (index, item) in items.iter().enumerate() {
            let record = UserRecord::from_json(item, rbac)
                .map_err(|e| format!("第 {} 条用户: {}", index + 1, e))?;
            if users.contains_key(&record.id) {
                return Err(format!("重复的用户 id: {}", record.id));
            }
            users.insert(record.id.clone(), record);
        }
        Ok(UsersStore {
            source: UsersSource::File,
            users,
        })
    }

    fn to_json(&self) -> Json {
        users_json(&self.users)
    }
}

impl UserRecord {
    fn from_json(value: &Json, rbac: &Rbac) -> Result<UserRecord, String> {
        let Json::Obj(fields) = value else {
            return Err("必须是对象".to_string());
        };
        if let Some((key, _)) = fields
            .iter()
            .find(|(k, _)| !matches!(k.as_str(), "id" | "role" | "disabled" | "display"))
        {
            return Err(format!(
                "未知字段 {}（只允许 id/role/disabled/display）",
                key
            ));
        }
        let id = value
            .str_at("id")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("缺少字符串字段 id")?
            .to_string();
        if !valid_user_id(&id) {
            return Err(format!("非法用户 id: {:?}", id));
        }
        let role = value
            .str_at("role")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("用户 {} 缺少字符串字段 role（删除用户请用 DELETE）", id))?
            .to_ascii_lowercase();
        if !valid_role_name(&role) {
            return Err(format!("用户 {} 的角色名非法: {}", id, role));
        }
        if !rbac.roles.contains_key(&role) {
            return Err(format!(
                "用户 {} 映射到未知角色 {}（先写角色矩阵）",
                id, role
            ));
        }
        let disabled = match value.get("disabled") {
            None => false,
            Some(Json::Bool(b)) => *b,
            Some(_) => return Err(format!("用户 {} 的 disabled 必须是布尔值", id)),
        };
        let display = match value.get("display") {
            None | Some(Json::Null) => None,
            Some(Json::Str(s)) => {
                let d = s.trim();
                if d.is_empty() {
                    None
                } else {
                    valid_display(d)?;
                    Some(d.to_string())
                }
            }
            Some(_) => return Err(format!("用户 {} 的 display 必须是字符串", id)),
        };
        Ok(UserRecord {
            id,
            role,
            disabled,
            display,
        })
    }
}

/// 用户存储状态与 `RbacConfig` 同构：`Invalid` 时启动失败 / 请求 503，
/// 绝不"当作空表"继续跑。
#[derive(Clone, Debug)]
enum UsersConfig {
    Valid(UsersStore),
    Invalid(String),
}

impl Default for UsersConfig {
    fn default() -> Self {
        UsersConfig::Valid(UsersStore::default())
    }
}

fn valid_display(display: &str) -> Result<(), String> {
    if display.chars().count() > 128 {
        return Err("display 最多 128 个字符".to_string());
    }
    if display.chars().any(|c| c.is_control()) {
        return Err("display 不能含控制字符".to_string());
    }
    Ok(())
}

/// 序列化用户表：`{"users":[{"id","role","disabled","display"?}]}`。
fn users_json(users: &std::collections::BTreeMap<String, UserRecord>) -> Json {
    Json::obj(vec![(
        "users",
        Json::Arr(users.values().map(user_record_json).collect()),
    )])
}

fn valid_role_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn valid_user_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && !id.chars().any(|c| c.is_control())
}

fn role_perms(value: &Json, allow_name: bool) -> Result<RolePerms, String> {
    let Json::Obj(items) = value else {
        return Err("角色定义必须是对象".to_string());
    };
    if let Some((key, _)) = items.iter().find(|(k, _)| {
        !matches!(k.as_str(), "write" | "audit" | "manage") && !(allow_name && k == "name")
    }) {
        return Err(format!("未知权限字段 {}（只允许 write/audit/manage）", key));
    }
    let bool_at = |name: &str| match value.get(name) {
        Some(Json::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("{} 必须是布尔值", name)),
        None => Err(format!("缺少 {} 布尔字段", name)),
    };
    Ok(RolePerms {
        write: bool_at("write")?,
        audit: bool_at("audit")?,
        manage: bool_at("manage")?,
    })
}

fn parse_roles(
    items: &[(String, Json)],
) -> Result<std::collections::BTreeMap<String, RolePerms>, String> {
    let mut roles = std::collections::BTreeMap::new();
    for (raw_name, spec) in items {
        let name = raw_name.trim().to_ascii_lowercase();
        if !valid_role_name(&name) {
            return Err(format!(
                "非法角色名: {:?}（只允许字母数字 _ - .）",
                raw_name
            ));
        }
        if roles.contains_key(&name) {
            return Err(format!("重复的角色名: {}", name));
        }
        let perms = role_perms(spec, false).map_err(|e| format!("角色 {}: {}", name, e))?;
        roles.insert(name, perms);
    }
    Ok(roles)
}

fn load_rbac(workspace: &std::path::Path) -> RbacConfig {
    let path = workspace.join(".ui").join("rbac.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return RbacConfig::Valid(Rbac::default_matrix())
        }
        Err(e) => return RbacConfig::Invalid(format!(".ui/rbac.json 不可读: {}", e)),
    };
    let parsed = match json::parse(text.trim()) {
        Ok(v) => v,
        Err(e) => return RbacConfig::Invalid(format!(".ui/rbac.json 不是合法 JSON: {}", e)),
    };
    match Rbac::from_json(&parsed) {
        Ok(rbac) => RbacConfig::Valid(rbac),
        Err(e) => RbacConfig::Invalid(format!(".ui/rbac.json 无效: {}", e)),
    }
}

/// 临时文件 + `rename` 的原子替换：读者要么看到旧内容，要么看到新内容，
/// 不会读到半个 JSON。`users.json` 与 `rbac.json` 共用这一条落盘路径。
fn write_atomic(path: &std::path::Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建 {} 失败: {}", dir.display(), e))?;
    }
    // 序号只用于避免同一毫秒内的两个写者抢同一个临时名。
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("state.json");
    let tmp = path.with_file_name(format!(
        "{}.tmp-{}-{}-{}",
        name,
        std::process::id(),
        ui_core::time::now_ms(),
        seq
    ));
    std::fs::write(&tmp, text.as_bytes())
        .map_err(|e| format!("写 {} 失败: {}", tmp.display(), e))?;
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(format!("替换 {} 失败: {}", path.display(), e))
        }
    }
}

fn save_rbac(workspace: &std::path::Path, rbac: &Rbac) -> Result<(), String> {
    let path = workspace.join(".ui").join("rbac.json");
    let mut text = rbac.to_json().to_pretty();
    text.push('\n');
    write_atomic(&path, &text)
}

fn save_users(workspace: &std::path::Path, users: &UsersStore) -> Result<(), String> {
    let path = workspace.join(".ui").join("users.json");
    let mut text = users.to_json().to_pretty();
    text.push('\n');
    write_atomic(&path, &text)
}

/// 读 `.ui/users.json`；不存在 = 回退 `rbac.json` 的 users 映射。
/// 存在但坏掉 = `Invalid`（启动失败 / 运行期 503），不做"猜一半"的修复。
fn load_users(workspace: &std::path::Path, rbac: &Rbac) -> UsersConfig {
    let path = workspace.join(".ui").join("users.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return UsersConfig::Valid(UsersStore::default())
        }
        Err(e) => return UsersConfig::Invalid(format!(".ui/users.json 不可读: {}", e)),
    };
    let parsed = match json::parse(text.trim()) {
        Ok(v) => v,
        Err(e) => return UsersConfig::Invalid(format!(".ui/users.json 不是合法 JSON: {}", e)),
    };
    match UsersStore::from_json(&parsed, rbac) {
        Ok(users) => UsersConfig::Valid(users),
        Err(e) => UsersConfig::Invalid(format!(".ui/users.json 无效: {}", e)),
    }
}

/// 当前生效的用户表：`users.json` 存在就只看它；否则把 `rbac.json` 的旧映射
/// 投影成同样的记录形状（停用状态未知，按启用处理）。
fn effective_users(
    store: &UsersStore,
    rbac: &Rbac,
) -> std::collections::BTreeMap<String, UserRecord> {
    match store.source {
        UsersSource::File => store.users.clone(),
        UsersSource::LegacyRbac => rbac
            .users
            .iter()
            .map(|(id, role)| {
                (
                    id.clone(),
                    UserRecord {
                        id: id.clone(),
                        role: role.clone(),
                        disabled: false,
                        display: None,
                    },
                )
            })
            .collect(),
    }
}

/// 先写盘，再换内存：盘上失败时内存保持旧表，避免"响应说成功、重启就回退"。
///
/// 第一次写用户表会把 Legacy 来源的映射整体带进 `users.json`：迁移是一次性的，
/// 之后 `rbac.json#users` 只作为"文件被删掉时的兜底"，不再是事实来源。
fn persist_users(hub: &Hub, next: &UsersStore) -> Result<(), String> {
    save_users(&hub.workspace, next)?;
    *hub_lock(&hub.users) = UsersConfig::Valid(next.clone());
    Ok(())
}

/// 权限快照：一次请求只解析一次，避免同一请求里矩阵被并发改动后前后不一致。
#[derive(Clone, Copy, Debug, Default)]
struct Perms {
    write: bool,
    audit: bool,
    manage: bool,
    owner: bool,
}

impl Actor {
    fn perms(&self, rbac: &Rbac) -> Perms {
        let mut out = Perms::default();
        for role in &self.roles {
            let Some(p) = rbac.roles.get(role) else {
                continue;
            };
            out.write |= p.write;
            out.audit |= p.audit;
            out.manage |= p.manage;
            // "owner only" 是角色名约束，不是"manage 更大一点"。
            if role == "owner" {
                out.owner = true;
            }
        }
        out
    }
}

/// 管理面写事务在锁内要重新确认的权限级别。
///
/// 与请求入口的路由判定同一套语义：改用户表要 `manage`，改角色矩阵只有
/// 角色名 `owner`。入口已经判过一次；锁内还必须再判一次（见
/// [`reauthorize_admin_write`]）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AdminCapability {
    Manage,
    Owner,
}

/// 身份头解析之后按管理面的用户表覆盖角色。
///
/// 锁顺序固定为 `rbac → users`（所有需要两把锁的地方都照这个顺序取），
/// 避免"读矩阵"和"写用户表"交叉时死锁。
/// - `users.json` 存在：它是唯一事实，记录里的 role/disabled 覆盖头里的角色；
/// - 不存在：回退 `.ui/rbac.json` 的 `users` 映射（M6 旧格式）。
///
/// 这两种覆盖都只改角色，绕不过代理密钥 / token / 来源校验。
fn apply_user_mapping(hub: &Hub, mut actor: Actor) -> Actor {
    let rbac_cfg = hub_lock(&hub.rbac);
    let users_cfg = hub_lock(&hub.users);
    if let (RbacConfig::Valid(rbac), UsersConfig::Valid(users)) = (&*rbac_cfg, &*users_cfg) {
        match users.source {
            UsersSource::File => {
                if let Some(record) = users.users.get(&actor.id) {
                    actor.roles = vec![record.role.clone()];
                    actor.disabled = record.disabled;
                }
            }
            UsersSource::LegacyRbac => {
                if let Some(role) = rbac.users.get(&actor.id) {
                    actor.roles = vec![role.clone()];
                }
            }
        }
    }
    actor
}

/// 定长比较：不按字节提前返回，避免用响应时间猜前缀。
///
/// 长度不同直接 false（长度本身不是秘密，也藏不住）。
fn secret_eq(got: &str, expected: &str) -> bool {
    let a = got.as_bytes();
    let b = expected.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Cookie 头里的 `ui_token` 是否与配置值定长相等。
///
/// 旧实现是 `cookie.contains("ui_token=<token>")`：`ui_token=<token>-suffix`
/// 或别的 cookie 值里恰好包含这段文本都会通过。这里按 `;` 拆 cookie、只比较
/// `ui_token` 这一项的完整值，并且比较本身复用 `secret_eq`。
fn cookie_token_ok(headers: &std::collections::HashMap<String, String>, expected: &str) -> bool {
    headers
        .get("cookie")
        .map(|cookie| {
            cookie.split(';').any(|part| {
                let Some((name, value)) = part.trim().split_once('=') else {
                    return false;
                };
                name.trim() == "ui_token" && secret_eq(value.trim(), expected)
            })
        })
        .unwrap_or(false)
}

/// 查询串里的 `t=<token>` 是否与配置值定长相等。
///
/// 只认完整的 `t` 键，且先做 URL 解码（`?t=abc%2Ddef`）。同样不按子串匹配。
fn query_token_ok(query: &str, expected: &str) -> bool {
    query.split('&').any(|kv| match kv.split_once('=') {
        Some((name, value)) if name == "t" => secret_eq(&pct_decode(value), expected),
        _ => false,
    })
}

/// 请求是否带对了受信代理密钥。没有配置密钥时**始终** false。
fn proxy_secret_ok(hub: &Hub, headers: &std::collections::HashMap<String, String>) -> bool {
    let Some(expected) = hub.trusted_proxy_secret.as_deref() else {
        return false;
    };
    if expected.is_empty() {
        return false;
    }
    headers
        .get("x-ui-proxy-secret")
        .map(|got| secret_eq(got.trim(), expected))
        .unwrap_or(false)
}

/// `--trusted-proxy` 必须同时给非空 `--trusted-proxy-secret`，否则拒绝启动。
///
/// 单独抽成函数是为了让"启动失败"这条边界能被单测直接钉住；错误文案里
/// **不出现密钥值**（启动失败信息会进终端、CI 日志、issue 截图）。
pub fn check_trusted_proxy_secret(
    trusted_proxy: Option<&str>,
    secret: Option<&str>,
) -> Result<(), String> {
    if trusted_proxy.is_none() {
        return Ok(());
    }
    match secret {
        Some(s) if !s.trim().is_empty() => Ok(()),
        _ => Err(
            "--trusted-proxy 必须同时提供非空的 --trusted-proxy-secret：\
             没有共享密钥时，127.0.0.1 上任意本机进程都能伪造 X-UI-* 身份"
                .to_string(),
        ),
    }
}

fn actor_from(
    hub: &Hub,
    headers: &std::collections::HashMap<String, String>,
    peer: Option<std::net::IpAddr>,
) -> Option<Actor> {
    let trusted = hub.trusted_proxy.as_deref()?;
    // 先验共享密钥再谈身份：源地址（loopback）只说明"同机"，不说明"是代理"。
    if !proxy_secret_ok(hub, headers) {
        return None;
    }
    let peer = peer?;
    let allowed = match trusted {
        "loopback" => peer.is_loopback(),
        ip => peer.to_string() == ip || (peer.is_loopback() && ip == "127.0.0.1"),
    };
    if !allowed {
        return None;
    }
    let id = headers
        .get("x-ui-userid")
        .or_else(|| headers.get("x-ui-user"))?
        .trim()
        .to_string();
    if id.is_empty() {
        return None;
    }
    let roles = headers
        .get("x-ui-roles")
        .map(|s| {
            s.split(',')
                .map(|r| r.trim().to_ascii_lowercase())
                .filter(|r| !r.is_empty())
                .collect()
        })
        .unwrap_or_default();
    Some(Actor {
        id,
        roles,
        disabled: false,
    })
}

fn hub_lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // 一个 panic 不该把整个 Web 服务永久变成 500：锁里的状态可能只是
    // 半更新的，但继续提供只读/后续任务比全部 unwrap 连锁失败好。
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Hub {
    /// 网页端**唯一**的脱敏点。
    ///
    /// 为什么在这里而不是前端：`/snapshot` 会把整个 `hub.log` 原样嵌进一份
    /// **可分享**的 HTML。前端打码只保护屏幕，保护不了"另存为 / 转发"。
    /// 判据与 `Journal` 落账门共用 `secrets`（单一来源），所以两边不会漂。
    /// 所有外发字符串还共用同一条跨事件状态链，避免在助手/工具出口之间拆片。
    ///
    /// 返回值写进事件的 `redacted` 字段：页面能说"这里抹过几处"，
    /// 而不是让人以为原本就是这样。
    fn redact(&self, event: &mut Json) -> usize {
        hub_lock(&self.redaction_stream).redact_json(event)
    }

    fn clear_log(&self) {
        hub_lock(&self.log).clear();
        self.min_seq.store(0, Ordering::SeqCst);
    }

    fn min_seq(&self) -> u64 {
        self.min_seq.load(Ordering::SeqCst)
    }

    /// 模型 assistant 正文的唯一发布口。正文交给 Hub 的统一跨事件门，
    /// 不在这里提前 finish，也不另起一份状态。
    fn push_assistant(&self, text: &str) {
        self.push(Json::obj(vec![
            ("type", Json::from("assistant")),
            ("text", Json::from(text)),
        ]));
    }

    fn push(&self, event: Json) {
        let _serial = hub_lock(&self.redaction_lock);
        self.push_locked(event);
    }

    /// 调用方必须持有 `redaction_lock`，保证脱敏流、会话名与发布顺序不可分割。
    fn push_locked(&self, mut event: Json) {
        // log → subs 是唯一锁顺序；取号也必须在 log 临界区内。
        // 否则并发事件可能乱序，订阅交接也可能同时收到 backlog 和 live 副本。
        let hits = self.redact(&mut event);
        self.push_redacted(event, hits);
    }

    /// 发布只需静态清洗的历史事件，不推进当前会话的活动威胁状态。
    fn push_static(&self, event: Json) {
        let _serial = hub_lock(&self.redaction_lock);
        self.push_static_locked(event);
    }

    fn push_static_locked(&self, mut event: Json) {
        let hits = ui_core::secrets::redact_json(&mut event);
        self.push_redacted(event, hits);
    }

    /// 发布已经由共享流处理过的事件。工具摘要必须从同一份安全全文派生，
    /// 不能再把原始分片推进一次，否则会消费前缀候选并让摘要拼回凭据。
    fn push_redacted(&self, mut event: Json, hits: usize) {
        if hits > 0 {
            event.set("redacted", Json::from(hits as u64));
            if event.str_at("type") == Some("assistant") && event.str_at("text") == Some("") {
                event.set("text", Json::from(DELTA_SAFE_NOTICE));
            }
        }
        // 每个事件带上产生它的会话：/snapshot 和前端据此丢弃切换前/切换后
        // 串进来的旧会话事件。
        let session = hub_lock(&self.session).clone();
        if !session.is_empty() {
            event.set("session", Json::from(session.as_str()));
        }
        let mut log = hub_lock(&self.log);
        let n = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        event.set("seq", Json::from(n));
        event.set("ts", Json::from(ui_core::time::now_ms()));
        let line = event.to_compact();
        log.push((n, line.clone()));
        // 日志不是内存泄漏：只保留最近一段，SSE 的 since 仍能补最近窗口。
        const MAX_HUB_LOG: usize = 5000;
        if log.len() > MAX_HUB_LOG {
            let excess = log.len() - MAX_HUB_LOG;
            log.drain(0..excess);
        }
        if let Some((first, _)) = log.first() {
            self.min_seq.store(*first, Ordering::SeqCst);
        }
        let mut subs = hub_lock(&self.subs);
        subs.retain(|tx| tx.send(line.clone()).is_ok());
    }

    /// 原子地复制待补事件并注册实时订阅。调用方释放锁后再写 backlog。
    fn subscribe(&self, since: u64) -> (Vec<String>, std::sync::mpsc::Receiver<String>) {
        let log = hub_lock(&self.log);
        let backlog = log
            .iter()
            .filter(|(n, _)| *n > since)
            .map(|(_, line)| line.clone())
            .collect();
        let (tx, rx) = channel::<String>();
        hub_lock(&self.subs).push(tx);
        (backlog, rx)
    }

    /// 浏览器回答一次审批，必须指名道姓。
    ///
    /// 旧实现是 `take().send(decision)`：谁回答都算、答几次都行，于是
    /// 「双击批准」= 批准两次，「页面开着上一轮的批准按钮」= 把答案投给
    /// 下一次审批。这里对不上身份就把原审批**放回去**，让它继续等人。
    fn answer(&self, approval_id: &str, call_id: &str, response: ApprovalResponse) -> Answer {
        let mut slot = self.approval.lock().unwrap();
        let pending = match slot.take() {
            Some(p) => p,
            // 没有人等在问：审批已超时/被取消/这一轮根本没有审批
            None => return Answer::Gone,
        };
        if pending.approval_id != approval_id || pending.call_id != call_id {
            let stale = Answer::Stale {
                expected_approval_id: pending.approval_id.clone(),
                expected_call_id: pending.call_id.clone(),
            };
            *slot = Some(pending);
            return stale;
        }
        let approval_id = pending.approval_id.clone();
        let call_id = pending.call_id.clone();
        match pending.tx.send(response) {
            Ok(()) => Answer::Accepted {
                approval_id,
                call_id,
            },
            // 内核那一头已经不在了（这一轮被取消后 drop 掉了接收端）
            Err(_) => Answer::Gone,
        }
    }

    /// 排队用的新任务：一个 ID、一个只属于它的取消令牌。
    fn new_task(&self, text: String) -> WebTask {
        let n = self.task_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let pending = self.pending_session.lock().unwrap().clone();
        let session = pending.unwrap_or_else(|| self.session.lock().unwrap().clone());
        WebTask {
            id: format!("t{}", n),
            text,
            session,
            cancel: ui_core::Cancel::new(),
        }
    }

    /// worker 取下一个待执行任务（队列头）。排队中被取消的已经不在队列里。
    ///
    /// 取走的同时就登记为 active：否则「worker 已拿走、还没写进 active」这一小段里
    /// 点停止会谁都对不上，`/api/cancel` 如实回答 idle，而任务照跑——
    /// 按钮按下去没反应，比报错更难查。
    fn take_queued(&self) -> Option<WebTask> {
        let task = {
            let mut q = hub_lock(&self.queue);
            if q.is_empty() {
                None
            } else {
                Some(q.remove(0))
            }
        };
        if let Some(t) = &task {
            *hub_lock(&self.active) = Some(t.clone());
        }
        task
    }

    /// 给 worker 的一记空信号：干活看的是队列，这颗子弹只是把它从 `recv` 上叫醒。
    fn wake_signal() -> WebTask {
        WebTask {
            id: String::new(),
            text: String::new(),
            session: String::new(),
            cancel: ui_core::Cancel::new(),
        }
    }

    /// 取走并清空「排队时被撤掉」的账（由 worker 写进日志）。
    fn take_skipped(&self) -> Vec<(String, String, String)> {
        std::mem::take(&mut *self.skipped.lock().unwrap())
    }

    /// 当前在跑的任务 + 排队中的任务 ID（给 /api/state 与页面用）。
    fn task_view(&self) -> (Option<String>, Vec<String>) {
        let active = hub_lock(&self.active).as_ref().map(|t| t.id.clone());
        let queued = hub_lock(&self.queue).iter().map(|t| t.id.clone()).collect();
        (active, queued)
    }

    /// 「停止」按钮的后端语义：先停正在跑的，再退回排队里的，都没有就是空闲。
    ///
    /// 带 `target` 时只动那一个任务。取消只置标志、不清标志——
    /// 令牌是每任务一个，所以「取消过」不会顺着队列流到下一个任务。
    fn cancel_task(&self, target: Option<&str>) -> Cancelled {
        let active = self.active.lock().unwrap().clone();
        if let Some(task) = active {
            if matches_target(&task.id, target) {
                task.cancel.cancel();
                // 审批正等着人点：取消要立刻打断那个等待，不然停止按钮
                // 要等到 300 秒超时才生效。
                self.clear_approval();
                return Cancelled::Active(task.id);
            }
        }
        let picked: Vec<WebTask> = {
            let mut q = self.queue.lock().unwrap();
            let hit: Vec<WebTask> = q
                .iter()
                .filter(|t| matches_target(&t.id, target))
                .cloned()
                .collect();
            q.retain(|t| !hit.iter().any(|h| h.id == t.id));
            hit
        };
        if picked.is_empty() {
            return Cancelled::Idle;
        }
        let ids: Vec<String> = picked.iter().map(|t| t.id.clone()).collect();
        for task in &picked {
            task.cancel.cancel();
            // 撤掉的这一条得留下"为什么没跑"。写日志的人只有 worker 一个，
            // 所以这里只记账，由 worker 醒来时补成 turn/skipped。
            self.skipped.lock().unwrap().push((
                task.id.clone(),
                task.text.chars().take(200).collect::<String>(),
                task.session.clone(),
            ));
        }
        Cancelled::Queued(ids)
    }

    /// 丢掉正在等待的审批：任务被取消了，答案没人要了。
    ///
    /// 先放锁再 push——`push` 拿的是 log/subs 两把锁，别在 approval 的
    /// 临界区里广播，锁顺序留一条就够（log → subs）。
    fn clear_approval(&self) {
        let pending = hub_lock(&self.approval).take();
        if let Some(pending) = pending {
            self.push(Json::obj(vec![
                ("type", Json::from("approval-stale")),
                ("approvalId", Json::from(pending.approval_id.as_str())),
                ("callId", Json::from(pending.call_id.as_str())),
            ]));
        }
    }

    /// 正在跑的任务是否已被取消（审批等待循环用它打断自己）。
    fn active_cancelled(&self) -> bool {
        self.active
            .lock()
            .unwrap()
            .as_ref()
            .map(|t| t.cancel.is_cancelled())
            .unwrap_or(false)
    }

    /// 入队，返回它排在第几位（0 = 下一个就轮到自己，给页面一个「前面还有几条」）。
    fn enqueue(&self, task: &WebTask) -> usize {
        let mut q = self.queue.lock().unwrap();
        let position = q.len();
        q.push(task.clone());
        position
    }

    /// 当前等待回答的审批身份（页面刷新后靠它把回执点对那张卡）。
    fn approval_view(&self) -> Option<(String, String)> {
        self.approval
            .lock()
            .unwrap()
            .as_ref()
            .map(|p| (p.approval_id.clone(), p.call_id.clone()))
    }

    /// 返回 id、已脱敏全文、已脱敏工具名与命中数。工具名也是模型可控字符串，
    /// 必须和正文共用一条流；摘要与全文元数据都复用这次结果，不能二次推进。
    fn store_tool_redacted(&self, name: &str, result: &ToolResult) -> (u64, String, String, usize) {
        let mut base = self.tool_base.lock().unwrap();
        let mut tools = self.tools.lock().unwrap();
        let (safe_name, name_hits) = hub_lock(&self.redaction_stream).redact_stream_text(name);
        // 同一条判据：点开「展开」看到的是完整输出，它比摘要更容易带出凭据。
        let mut text = Json::from(result.combined_text());
        let text_hits = self.redact(&mut text);
        let hits = name_hits + text_hits;
        let safe_text = match &text {
            Json::Str(text) => text.clone(),
            _ => String::new(),
        };
        let session = hub_lock(&self.session).clone();
        tools.push(Json::obj(vec![
            ("name", Json::from(safe_name.as_str())),
            ("ok", Json::Bool(result.ok)),
            ("text", text),
            ("redacted", Json::from(hits as u64)),
            ("session", Json::from(session.as_str())),
        ]));
        // 完整输出也必须有上限：一个长会话不能让所有历史工具输出永久驻留。
        const MAX_TOOLS: usize = 500;
        if tools.len() > MAX_TOOLS {
            let excess = tools.len() - MAX_TOOLS;
            tools.drain(0..excess);
            *base += excess as u64;
        }
        (*base + tools.len() as u64, safe_text, safe_name, hits)
    }

    fn tool(&self, id: u64) -> Option<Json> {
        // id 的基准和数组必须在同一临界区读：写入方裁剪时两者一起变化，
        // 分两次取锁会把 N 错配成 N+1 的全文。
        let item = {
            let base = self.tool_base.lock().unwrap();
            let tools = self.tools.lock().unwrap();
            let idx = id.checked_sub(*base + 1)?;
            tools.get(idx as usize)?.clone()
        };
        let current = hub_lock(&self.session).clone();
        if item.str_at("session") != Some(current.as_str()) {
            return None;
        }
        Some(item)
    }
}

/// 认不出的批准词仍然按拒绝处理（安全默认不变），但不能**静默**降级：
/// 页面写着"已拒绝"，人以为自己点的是"允许"，是查不出来的那一类事故。
fn verdict_note(verdict: &str) -> Option<&'static str> {
    if verdict.is_empty() {
        return Some("请求里没有 verdict，按拒绝处理");
    }
    if ApprovalResponse::is_known_verdict(verdict) {
        return None;
    }
    Some("不认识的批准词，按拒绝处理")
}

/// `/api/approve` 的三种结局，必须让页面分辨得出来。
#[derive(Debug)]
enum Answer {
    Accepted {
        approval_id: String,
        call_id: String,
    },
    /// 身份不符：原审批还在等，页面该刷新成当前那张卡
    Stale {
        expected_approval_id: String,
        expected_call_id: String,
    },
    /// 没有在等的审批了（超时/取消/这一轮没有审批）
    Gone,
}

/// `/api/cancel` 打到了什么上。
#[derive(Debug)]
enum Cancelled {
    Active(String),
    Queued(Vec<String>),
    Idle,
}

/// `target` 为空表示「不管是谁都算」，否则必须点名对上 ID。
fn matches_target(id: &str, target: Option<&str>) -> bool {
    match target {
        None => true,
        Some(wanted) => wanted == id,
    }
}

/// 模型增量不直接进入浏览器：任意分片都可能跨回复/跨任务拼成凭据。
///
/// 只在收到首个增量时发一条固定提示；权威正文由 `assistant` 整条发布并经 Hub 脱敏。
/// 提示是常量，不包含、也不缓存任何模型分片。
/// 这不是渐进式脱敏的折中，而是从协议层取消“可拼接的模型原文分片”。
const DELTA_SAFE_NOTICE: &str = "[模型正在生成；正文将在回复完成后安全显示]";

#[derive(Default)]
struct WebHooks {
    hub: Arc<Hub>,
    /// 当前任务 ID：用户正文在 Journal 落账后随事件一起展示。
    task_id: String,
    /// `ui serve --yes`：自动批准，不再等浏览器（脚本/演示用）
    auto_yes: bool,
    /// 当前回复是否已发布固定提示；不缓存增量原文。
    delta_notice_sent: bool,
}

impl WebHooks {
    /// 首个模型增量发布固定提示；同一回复的后续增量不重复发布。
    fn publish_delta_notice(&mut self) {
        if self.delta_notice_sent {
            return;
        }
        self.delta_notice_sent = true;
        self.hub.push(Json::obj(vec![
            ("type", Json::from("delta")),
            ("text", Json::from(DELTA_SAFE_NOTICE)),
        ]));
    }

    /// 事件边界结束当前预览；下一条回复可以重新显示固定提示。
    fn flush_pending_delta(&mut self) {
        self.delta_notice_sent = false;
    }

    /// 最终 assistant 事件是权威文本；临时提示不能抢在它前面重放一遍。
    fn discard_pending_delta(&mut self) {
        self.delta_notice_sent = false;
    }
}

impl Hooks for WebHooks {
    fn on_user(&mut self, text: &str) {
        self.hub.push(Json::obj(vec![
            ("type", Json::from("user")),
            ("taskId", Json::from(self.task_id.as_str())),
            ("text", Json::from(text)),
        ]));
    }

    fn on_delta(&mut self, text: &str) {
        if !text.is_empty() {
            self.publish_delta_notice();
        }
    }

    fn on_assistant(&mut self, text: &str) {
        self.discard_pending_delta();
        self.hub.push_assistant(text);
    }

    fn on_snapshot(&mut self, snapshot: &Snapshot) {
        self.flush_pending_delta();
        // 右栏「当前步」的数据源：分段 + 计价，和 journal 同一处产生。
        self.hub.push(Json::obj(vec![
            ("type", Json::from("snapshot")),
            ("id", Json::from(snapshot.id.as_str())),
            ("tokens", Json::from(snapshot.tokens)),
            ("bytes", Json::from(snapshot.bytes)),
            (
                "sections",
                Json::Arr(
                    snapshot
                        .sections
                        .iter()
                        .map(|s| {
                            Json::obj(vec![
                                ("id", Json::from(s.id)),
                                ("owner", Json::from(s.owner)),
                                ("tokens", Json::from(s.tokens)),
                                ("bytes", Json::from(s.bytes)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ]));
    }

    fn on_decision(&mut self, call_id: &str, tool: &str, decision: Decision, reason: &str) {
        self.flush_pending_delta();
        self.hub.push(Json::obj(vec![
            ("type", Json::from("decision")),
            ("callId", Json::from(call_id)),
            ("tool", Json::from(tool)),
            ("decision", Json::from(decision.name())),
            ("reason", Json::from(reason)),
        ]));
    }

    fn on_tool(&mut self, name: &str, _args: &Json, result: &ToolResult) {
        self.flush_pending_delta();
        let _serial = hub_lock(&self.hub.redaction_lock);
        // 完整输出单独存：列表里只发摘要，点开时再按 id 取。摘要从已经
        // 过门的全文派生，不再把同一份原始正文送进共享流第二次。
        let (id, safe_text, safe_name, stream_hits) = self.hub.store_tool_redacted(name, result);
        // 失败时优先展示已经过门的错误摘要；stdout 仍完整保存在 tools 全文里。
        // 不能直接读 result.error，那会绕过 Journal/Hub 共用的脱敏流。
        let detail = tool_summary_from_safe_text(&safe_text, result.ok);
        let mut event = Json::obj(vec![
            ("type", Json::from("tool")),
            ("name", Json::from(safe_name.as_str())),
            ("ok", Json::Bool(result.ok)),
            ("detail", Json::from(detail)),
            ("id", Json::from(id)),
        ]);
        if let Some(step) = result.meta.get("step").cloned() {
            event.set("step", step);
        }
        // 结构字段只做静态检测；name/detail 已经是共享流的安全输出。
        let static_hits = ui_core::secrets::redact_json(&mut event);
        let redacted = stream_hits + static_hits;
        self.hub.push_redacted(event, redacted);
    }

    fn on_budget(&mut self, tokens: u64, calls: u64) {
        self.flush_pending_delta();
        self.hub.push(Json::obj(vec![
            ("type", Json::from("budget")),
            ("tokens", Json::from(tokens)),
            ("calls", Json::from(calls)),
        ]));
    }

    /// 通用钩子：把内核写的**具名事件**（memory/used、effect/observed…）推给页面。
    ///
    /// 有了它，以后新增事件子类型不需要再往 Hooks trait 上加回调。
    /// 只推 `kind` 与 `payload`，不带 seq/hash——页面要的是"发生了什么"，
    /// 链的完整性由 `ui verify` 负责。
    fn on_event(&mut self, event: &Json) {
        self.flush_pending_delta();
        let kind = match event.str_at("kind") {
            Some(k) => k.to_string(),
            None => return,
        };
        self.hub.push(Json::obj(vec![
            ("type", Json::from("journal")),
            ("kind", Json::from(kind)),
            (
                "payload",
                event.get("payload").cloned().unwrap_or(Json::Null),
            ),
        ]));
    }

    fn on_compact(&mut self, before: u64, after: u64, dropped: usize) {
        self.flush_pending_delta();
        self.hub.push(Json::obj(vec![
            ("type", Json::from("compact")),
            ("before", Json::from(before)),
            ("after", Json::from(after)),
            ("dropped", Json::from(dropped)),
        ]));
    }

    fn on_approval(&mut self, req: &ApprovalRequest) -> ApprovalResponse {
        self.flush_pending_delta();
        if self.auto_yes {
            self.hub.push(Json::obj(vec![
                ("type", Json::from("approved")),
                ("verdict", Json::from("auto")),
                ("scope", Json::from(ApprovalScope::Once.name())),
                ("approvalId", Json::from(req.approval_id.as_str())),
                ("callId", Json::from(req.call_id.as_str())),
                // 页面和日志说同一件事：这笔是 `--yes` 替人批的。
                ("via", Json::from("auto")),
            ]));
            // `--yes` 是命令行替人点的批准：日志里必须留下 via=auto，
            // 否则这份轨迹看上去像有人逐条看过现场。
            return ApprovalResponse::allow_once().via("auto");
        }
        let (tx, rx) = channel::<ApprovalResponse>();
        *self.hub.approval.lock().unwrap() = Some(PendingApproval {
            approval_id: req.approval_id.clone(),
            call_id: req.call_id.clone(),
            tx,
        });
        self.hub.push(Json::obj(vec![
            ("type", Json::from("approval")),
            ("approvalId", Json::from(req.approval_id.as_str())),
            ("callId", Json::from(req.call_id.as_str())),
            ("tool", Json::from(req.tool.as_str())),
            (
                "effects",
                Json::Arr(
                    req.effects
                        .iter()
                        .map(|e| Json::from(e.describe()))
                        .collect(),
                ),
            ),
            ("args", Json::from(req.args.to_pretty())),
            ("reason", Json::from(req.reason.as_str())),
        ]));
        // 浏览器不回答就按拒绝处理；「停止」也要能打断这个等待，否则按钮没反应。
        let started = std::time::Instant::now();
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(200)) {
                Ok(response) => {
                    let mut done = Json::obj(vec![
                        ("type", Json::from("approved")),
                        ("verdict", Json::from(response.decision.name())),
                        ("scope", Json::from(response.scope.name())),
                        ("approvalId", Json::from(req.approval_id.as_str())),
                        ("callId", Json::from(req.call_id.as_str())),
                    ]);
                    // 页面显示的"已拒绝"有可能是我们没听懂那句话：和日志一样，
                    // 代答要当场说清是谁替人做的决定，不能只留在 JSONL 里。
                    if let Some(via) = response.via {
                        done.set("via", Json::from(via));
                    }
                    self.hub.push(done);
                    return response;
                }
                // 接收端被 hub 丢弃（取消或超时清理），没人要这个答案了
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    let verdict = if self.hub.active_cancelled() {
                        "cancelled"
                    } else {
                        "stale"
                    };
                    self.push_end(verdict, req);
                    // 账本要分得清"没人回答了"和"有人说了不"：前者是取消/失效，
                    // 后者是决定。两者都记成 deny 会让复盘把卡顿读成否决。
                    return ApprovalResponse::deny().via(verdict);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if self.hub.active_cancelled() {
                        self.hub.clear_approval();
                        self.push_end("cancelled", req);
                        return ApprovalResponse::deny().via("cancelled");
                    }
                    if started.elapsed().as_secs() > 300 {
                        self.hub.clear_approval();
                        self.push_end("timeout", req);
                        return ApprovalResponse::deny().via("timeout");
                    }
                }
            }
        }
    }
}

/// 收尾事件不属于 `Hooks` 契约，单独放一个 impl。
impl WebHooks {
    /// 审批没有正常收到回答时的收尾事件（cancelled / timeout / stale）。
    fn push_end(&self, verdict: &str, req: &ApprovalRequest) {
        self.hub.push(Json::obj(vec![
            ("type", Json::from("approved")),
            ("verdict", Json::from(verdict)),
            ("approvalId", Json::from(req.approval_id.as_str())),
            ("callId", Json::from(req.call_id.as_str())),
        ]));
    }
}

/// 从已经过 Journal/Hub 脱敏门的合并正文派生列表摘要。
/// 失败时优先展示 `[错误]` 段，避免 stdout 首行盖掉失败原因；空正文也不能
/// 泄漏原始 error 或私档指针，只能给固定占位说明。
fn tool_summary_from_safe_text(safe_text: &str, ok: bool) -> String {
    let first_line = || {
        safe_text
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string()
    };
    if !ok {
        if let Some((_, error)) = safe_text.rsplit_once("\n\n[错误] ") {
            return error.lines().next().unwrap_or("").trim().to_string();
        }
        if safe_text.is_empty() {
            return "工具执行失败（输出已脱敏扣留）".to_string();
        }
    }
    first_line()
}

/// 把 journal 的事件翻译成页面消费的 UI 事件。
///
/// 只翻译“聊天里需要看见”的四类：user / assistant / tool / turn。
/// 审批、快照、预算等内部事件不重放，避免重连时伪造一张已经过期的审批卡。
/// `preserve_stream=true` 时历史已经过 Journal 的门，只做静态展示，不能消耗
/// 当前会话刚恢复的候选或 PEM 抑制状态。启动与切会话先从 Journal 恢复状态，
/// 再走 true；false 只供直接重放旧日志的兼容测试使用。
fn replay_journal_into_hub_mode(hub: &Hub, path: &std::path::Path, preserve_stream: bool) {
    replay_journal_into_hub_impl(hub, path, preserve_stream, false);
}

/// 会话切换持有 `redaction_lock` 时重放历史，避免重新取锁造成死锁。
fn replay_journal_into_hub_locked(hub: &Hub, path: &std::path::Path, preserve_stream: bool) {
    replay_journal_into_hub_impl(hub, path, preserve_stream, true);
}

fn replay_journal_into_hub_impl(
    hub: &Hub,
    path: &std::path::Path,
    preserve_stream: bool,
    lock_held: bool,
) {
    let events = match ui_core::Journal::read(path) {
        Ok((events, _)) => events,
        Err(_) => return,
    };
    let publish = |event: Json| {
        if lock_held {
            if preserve_stream {
                hub.push_static_locked(event);
            } else {
                hub.push_locked(event);
            }
        } else if preserve_stream {
            hub.push_static(event);
        } else {
            hub.push(event);
        }
    };
    for event in events {
        let Some(kind) = event.str_at("kind") else {
            continue;
        };
        if kind == "model/response" {
            if let Some(text) = event.str_at("content").filter(|s| !s.is_empty()) {
                publish(Json::obj(vec![
                    ("type", Json::from("assistant")),
                    ("text", Json::from(text)),
                ]));
            }
            continue;
        }
        let ui_event = match kind {
            "turn/start" => event.str_at("prompt").map(|text| {
                Json::obj(vec![
                    ("type", Json::from("user")),
                    ("text", Json::from(text)),
                ])
            }),
            "tool/output" => {
                let ok = event.bool_at("ok").unwrap_or(true);
                let detail = if !ok && event.str_at("withheld").is_some() {
                    // 私档正文不进 Hub；重放只能显示固定失败占位，不能把私档
                    // 文件指针当成失败原因发给页面。
                    "工具执行失败（输出已按隐私清单扣留）".to_string()
                } else {
                    let text = event.str_at("text").unwrap_or("");
                    let summary = tool_summary_from_safe_text(text, ok);
                    if ok && summary.is_empty() {
                        event.str_at("file").map(|file| {
                            format!(
                                "输出 {} 字，原文在 {}（需要时用 fs_read）",
                                event.u64_at("chars").unwrap_or(0),
                                file
                            )
                        }).unwrap_or_default()
                    } else {
                        summary
                    }
                };
                let clipped: String = detail.chars().take(4000).collect();
                Some(Json::obj(vec![
                    ("type", Json::from("tool")),
                    ("name", Json::from(event.str_at("tool").unwrap_or("tool"))),
                    ("ok", Json::Bool(ok)),
                    ("detail", Json::from(clipped.as_str())),
                ]))
            }
            "turn/end" => Some(Json::obj(vec![
                ("type", Json::from("turn")),
                (
                    "reason",
                    Json::from(event.str_at("reason").unwrap_or("done")),
                ),
                ("steps", Json::from(event.u64_at("steps").unwrap_or(0))),
                ("calls", Json::from(event.u64_at("toolCalls").unwrap_or(0))),
            ])),
            "review/apply" => Some(Json::obj(vec![
                ("type", Json::from("review")),
                (
                    "checkpoint",
                    Json::from(event.str_at("checkpoint").unwrap_or("")),
                ),
                ("written", Json::from(event.u64_at("written").unwrap_or(0))),
                ("removed", Json::from(event.u64_at("removed").unwrap_or(0))),
                (
                    "actor",
                    Json::from(event.str_at("actor").unwrap_or("unknown")),
                ),
            ])),
            _ => None,
        };
        if let Some(event) = ui_event {
            publish(event);
        }
    }
}

/// 当前任务的只读展示投影。优先读取 Agent 写入的显式 run/step 事件
/// （source=events）；旧日志没有这些事件时退回从工具事件推导。
fn run_view(hub: &Hub) -> Json {
    use std::sync::atomic::Ordering;
    let busy = hub.busy.load(Ordering::SeqCst);
    let waiting = hub.approval.lock().map(|g| g.is_some()).unwrap_or(false);
    let log = hub.log.lock().unwrap().clone();
    let mut task = String::new();
    let mut tool_calls = 0u64;
    let mut event_count = 0u64;
    let mut last_turn = String::new();
    let mut last_error = String::new();
    let mut phase = "understand".to_string();
    let mut saw_step = false;
    let mut saw_plan = false;
    let mut step_events = 0u64;
    let mut last_step = 0u64;
    for (_seq, line) in &log {
        let Ok(ev) = json::parse(line) else { continue };
        event_count += 1;
        match ev.str_at("type") {
            Some("user") => {
                if let Some(text) = ev.str_at("text") {
                    task = text.to_string();
                }
            }
            Some("tool") => {
                tool_calls += 1;
                let name = ev.str_at("name").unwrap_or("");
                phase = match name {
                    "fs_write" | "fs_edit" | "fs_append" | "patch" | "fs_mv" => "edit",
                    "shell" => "verify",
                    "fs_read" | "grep" | "tree" | "fs_search" => "understand",
                    "todo" | "skill" => "plan",
                    _ => "edit",
                }
                .to_string();
            }
            Some("approval") => phase = "approval".to_string(),
            Some("turn") => {
                last_turn = ev.str_at("reason").unwrap_or("done").to_string();
                phase = "review".to_string();
            }
            Some("error") => {
                last_error = ev.str_at("message").unwrap_or("error").to_string();
            }
            Some("journal") => {
                if ev.str_at("kind") == Some("run/plan") {
                    saw_plan = true;
                }
                if ev.str_at("kind") == Some("run/step") {
                    if let Some(payload) = ev.get("payload") {
                        if let Some(next_phase) = payload.str_at("phase") {
                            phase = next_phase.to_string();
                        }
                        if let Some(step) = payload.u64_at("step") {
                            last_step = step;
                        }
                        saw_step = true;
                        step_events += 1;
                    }
                }
            }
            _ => {}
        }
    }
    let stopped = matches!(last_turn.as_str(), "cancelled" | "cancel" | "cancelled-by-user");
    let status = if waiting {
        "waiting_approval"
    } else if busy {
        "running"
    } else if last_turn.is_empty() {
        "idle"
    } else if last_turn == "done" {
        "done"
    } else if stopped {
        "cancelled"
    } else {
        "failed"
    };
    let phases = [
        ("understand", "理解仓库", "读取相关文件，确认边界"),
        ("plan", "计划", "确定修改范围与验证方式"),
        ("edit", "编辑", "更新文件"),
        ("verify", "验证", "运行检查或测试"),
        ("review", "审阅", "等待你确认修改"),
    ];
    let active_idx = phases.iter().position(|(id, _, _)| *id == phase).unwrap_or(0);
    let steps = phases
        .iter()
        .enumerate()
        .map(|(i, (id, label, detail))| {
            let step_status = if status == "done" {
                "done"
            } else if status == "idle" || status == "cancelled" {
                "pending"
            } else if i < active_idx {
                "done"
            } else if i == active_idx {
                if waiting || status == "failed" { "paused" } else { "active" }
            } else {
                "pending"
            };
            Json::obj(vec![
                ("id", Json::from(*id)),
                ("label", Json::from(*label)),
                ("status", Json::from(step_status)),
                ("detail", Json::from(*detail)),
            ])
        })
        .collect::<Vec<_>>();
    let checkpoint = ui_core::checkpoint::list(&hub.workspace)
        .ok()
        .and_then(|rows| rows.first().cloned());
    let max_steps = *hub.run_max_steps.lock().unwrap();
    Json::obj(vec![
        (
            "source",
            Json::from(if saw_plan || saw_step { "events" } else { "derived" }),
        ),
        ("runId", Json::from(format!("run-{}", event_count))),
        ("task", Json::from(if task.is_empty() { "新任务" } else { task.as_str() })),
        ("status", Json::from(status)),
        ("phase", Json::from(phase.as_str())),
        ("steps", Json::Arr(steps)),
        ("toolCalls", Json::from(tool_calls)),
        (
            "maxSteps",
            match max_steps {
                Some(n) => Json::from(n),
                None => Json::Null,
            },
        ),
        ("eventCount", Json::from(event_count)),
        ("stepEvents", Json::from(step_events)),
        ("lastStep", Json::from(last_step)),
        ("lastTurn", Json::from(last_turn.as_str())),
        ("lastError", Json::from(last_error.as_str())),
        ("waitingApproval", Json::Bool(waiting)),
        ("checkpoint", checkpoint.unwrap_or(Json::Null)),
        ("seq", Json::from(hub.seq.load(Ordering::SeqCst))),
        ("updatedAt", Json::from(ui_core::time::now_ms())),
    ])
}

pub fn serve(
    mut agent: Agent,
    addr: &str,
    ready: Json,
    splash: bool,
    auto_yes: bool,
    bundles: Option<&str>,
    bench: Option<&str>,
    token: Option<&str>,
    session_arg: Option<&str>,
    trusted_proxy: Option<&str>,
    trusted_proxy_secret: Option<&str>,
    project_root: Option<&str>,
) -> Result<(), String> {
    // fail closed：开启受信代理却没有共享密钥时宁可起不来，也不接受源地址当身份。
    check_trusted_proxy_secret(trusted_proxy, trusted_proxy_secret)?;
    let mut hub0 = Hub::default();
    hub0.tools_base = Mutex::new(agent.tools.clone());
    hub0.max_steps_base = Mutex::new(agent.max_steps);
    hub0.require_write_base = Mutex::new(agent.require_write);
    hub0.provider_base = Mutex::new(Some(agent.model.name().to_string()));
    hub0.bench = bench.map(str::to_string);
    hub0.trusted_proxy = trusted_proxy.map(str::to_string);
    hub0.trusted_proxy_secret = trusted_proxy_secret
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    hub0.audit_hmac_key = std::env::var("UI_AUDIT_HMAC_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty());
    hub0.audit_key_id = std::env::var("UI_AUDIT_KEY_ID")
        .ok()
        .filter(|s| !s.trim().is_empty());
    hub0.token = match token {
        // `--token off` 明确表示不校验（本地脚本/截图用）
        Some("off") | Some("none") => String::new(),
        Some(t) => t.to_string(),
        // 项目选择器通过环境变量把父服务令牌交给子服务；不放进 argv，
        // 避免出现在 ps / 进程命令行里。
        None => std::env::var("UI_SERVE_TOKEN")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or(make_token()?),
    };
    hub0.bundles = match bundles {
        Some(p) => std::path::PathBuf::from(p),
        None => std::path::Path::new(ready.str_at("workspace").unwrap_or(".")).join("experiments"),
    };
    hub0.workspace = std::path::PathBuf::from(ready.str_at("workspace").unwrap_or("."));
    hub0.project_root = match project_root {
        Some(raw) if !raw.trim().is_empty() => {
            let p = std::fs::canonicalize(raw)
                .map_err(|e| format!("项目根目录不可访问: {} ({})", raw, e))?;
            if !p.is_dir() {
                return Err(format!("项目根目录不是目录: {}", p.display()));
            }
            Some(p)
        }
        _ => None,
    };
    // RBAC / 用户表都在监听之前加载：文件坏了宁可起不来，也不能带着一份
    // "看起来正常"的权限矩阵对外服务。缺失 = 内置矩阵 / 回退旧用户映射；
    // 损坏 = 拒绝启动。
    let rbac_loaded = load_rbac(&hub0.workspace);
    let users_loaded = match &rbac_loaded {
        RbacConfig::Valid(rbac) => load_users(&hub0.workspace, rbac),
        // 下一段就会因为这个 RBAC 错误拒绝启动，这里只需要一个占位。
        RbacConfig::Invalid(_) => UsersConfig::Valid(UsersStore::default()),
    };
    if let RbacConfig::Invalid(e) = &rbac_loaded {
        return Err(format!("RBAC 配置不可用，拒绝启动（fail closed）: {}", e));
    }
    if let UsersConfig::Invalid(e) = &users_loaded {
        return Err(format!("用户存储不可用，拒绝启动（fail closed）: {}", e));
    }
    hub0.rbac = Mutex::new(rbac_loaded);
    hub0.users = Mutex::new(users_loaded);
    hub0.epoch = ui_core::time::now_ms();
    let initial_session = session_arg.unwrap_or("default").to_string();
    if !valid_session(&initial_session) {
        return Err("拒绝使用非法或疑似凭据的会话名".to_string());
    }
    *hub0.session.lock().unwrap() = initial_session.clone();
    let hub = Arc::new(hub0);
    // 页面事件源同样从 journal 恢复：否则 `ui serve` 一重启，日志还在，
    // 页面却是空的；切会话时目标历史也永远不会出现。
    let initial_path = session_file(&hub.workspace, &initial_session);
    if initial_path.exists() {
        // 页面看到的历史必须和模型下一次看到的上下文一致；只 replay UI
        // 不恢复 Agent 历史，会让用户以为它在续聊，模型其实失忆。
        agent
            .switch_journal(&initial_path)
            .map_err(|e| format!("恢复初始会话失败: {}", e))?;
    }
    let initial_key = journal_state_key(&initial_path);
    let initial_snapshot = restore_hub_snapshot_from_journal(&initial_path)
        .ok_or_else(|| "恢复初始会话的脱敏流状态失败（fail closed）".to_string())?;
    *hub_lock(&hub.redaction_stream) = initial_snapshot.0.clone();
    hub_lock(&hub.redaction_streams).insert(initial_key.clone(), initial_snapshot);
    *hub_lock(&hub.redaction_path) = Some(initial_key);
    // 历史已经过 Journal 的门；恢复威胁状态后只做静态展示，不能再次推进活动流。
    replay_journal_into_hub_mode(&hub, &initial_path, true);
    // 通道只是「队列里有活」的信号：真正执行哪个任务以 hub.queue 为准，
    // 这样排队期间被取消（已从队列摘走）的任务不会被 worker 再捡起来。
    let (task_tx, task_rx) = channel::<WebTask>();
    hub.splash.store(splash, Ordering::SeqCst);
    *hub.mode.lock().unwrap() = agent.mode;

    let model_label = ready.str_at("model").unwrap_or("").to_string();
    let ws_label = ready.str_at("workspace").unwrap_or("").to_string();
    *hub.ready.lock().unwrap() = Some(ready);

    // 开场一条会话信息：页面用它显示模型与工作区，快照里也留得下
    hub.push(Json::obj(vec![
        ("type", Json::from("session")),
        ("model", Json::from(model_label.as_str())),
        ("workspace", Json::from(ws_label.as_str())),
    ]));

    // Agent 独占一个工作线程：HTTP 线程只负责转发
    {
        let hub = Arc::clone(&hub);
        let mut agent = agent;
        std::thread::spawn(move || {
            while let Ok(signal) = task_rx.recv() {
                let _ = signal;
                // 排队期间被撤掉的任务：这一轮压根不该开始——不烧预算、不叫模型。
                // 但它**必须留下痕迹**：这条任务确实存在过、被撤掉了、为什么没跑。
                // 只在 SSE 里喊一嗓子等于事后查不到，日志才是这套内核的账本。
                // 每条任务入队时已记录原会话；补记前先切到该会话，绝不能写进
                // 当前 UI 会话。相同会话相邻处理，保留跨事件脱敏状态。
                let mut skipped = hub.take_skipped();
                skipped.sort_by(|a, b| a.2.cmp(&b.2));
                for (id, text, task_session) in skipped {
                    if let Err(e) = append_skipped_audit(
                        &mut agent,
                        &hub,
                        &id,
                        &text,
                        &task_session,
                        "cancelled-while-queued",
                    ) {
                        eprintln!("{}", e);
                        hub.push(Json::obj(vec![
                            ("type", Json::from("error")),
                            ("taskId", Json::from(id.as_str())),
                            ("message", Json::from(e)),
                        ]));
                        return;
                    }
                }
                // 队列为准：排队中被取消的任务已被 cancel_task 摘走，这里拿不到就是空闲。
                let task = match hub.take_queued() {
                    Some(t) => t,
                    None => {
                        // 空闲时也能切换会话：POST /api/session 发 wake 信号，
                        // worker 在真正有消息前把 Agent/Hub 切到目标日志。
                        let pending = hub.pending_session.lock().unwrap().clone();
                        if let Some(name) = pending {
                            if let Err(e) = switch_agent_to_task_session(&mut agent, &hub, &name) {
                                hub.push(Json::obj(vec![
                                    ("type", Json::from("error")),
                                    ("message", Json::from(e)),
                                ]));
                            }
                        }
                        continue;
                    }
                };
                hub.busy.store(true, Ordering::SeqCst);
                agent.mode = *hub_lock(&hub.mode);
                // 会话切换跟着任务走：任务入队时记录了它属于哪个会话。
                // 用全局 pending 值会把切换前排队的旧任务一起搬到新会话。
                let task_session = task.session.clone();
                if let Err(e) = switch_agent_to_task_session(&mut agent, &hub, &task_session) {
                    *hub_lock(&hub.active) = None;
                    hub.busy.store(false, Ordering::SeqCst);
                    hub.push(Json::obj(vec![
                        ("type", Json::from("error")),
                        ("taskId", Json::from(task.id.as_str())),
                        ("message", Json::from(e)),
                    ]));
                    continue;
                }
                // 刚认领就被撤：`take_queued` 已经把它记成 active，所以这一路也会走到这儿。
                // 同样是"没开始"，账要照记，active 要清掉，否则停止按钮下次点到旧任务。
                if task.cancel.is_cancelled() {
                    *hub_lock(&hub.active) = None;
                    hub.busy.store(false, Ordering::SeqCst);
                    if let Err(e) = append_skipped_audit(
                        &mut agent,
                        &hub,
                        &task.id,
                        &task.text,
                        &task.session,
                        "cancelled-on-claim",
                    ) {
                        eprintln!("{}", e);
                        hub.push(Json::obj(vec![
                            ("type", Json::from("error")),
                            ("taskId", Json::from(task.id.as_str())),
                            ("message", Json::from(e)),
                        ]));
                        return;
                    }
                    hub.push(Json::obj(vec![
                        ("type", Json::from("task-cancelled")),
                        ("taskId", Json::from(task.id.as_str())),
                        ("stage", Json::from("queued")),
                    ]));
                    continue;
                }
                // 按轮参数：最大步数在下一次 run 前应用；其余启动参数仍由
                // CLI 决定，页面不伪装可调。
                agent.max_steps = hub
                    .run_max_steps
                    .lock()
                    .unwrap()
                    .unwrap_or_else(|| *hub.max_steps_base.lock().unwrap());
                // 每轮从启动基线恢复，再按页面选择过滤；插件/MCP 工具也在
                // 基线里，不能因一次过滤永久丢失。
                agent.tools = hub.tools_base.lock().unwrap().clone();
                if let Some(want) = hub.run_tools.lock().unwrap().as_ref() {
                    agent.tools.retain(|t| want.iter().any(|n| n == t.name));
                }
                if let Some(name) = hub.run_provider.lock().unwrap().clone() {
                    if let Ok(model) = provider_model(&hub.workspace, &name) {
                        agent.model = model;
                    }
                } else if let Some(base) = hub.provider_base.lock().unwrap().clone() {
                    // 只有能在 provider 注册表里找到的启动模型才恢复；mock/fusion
                    // 等非 provider 模型保持当前对象，避免把模型静默换错。
                    if let Ok(model) = provider_model(&hub.workspace, &base) {
                        agent.model = model;
                    }
                }
                agent.require_write = hub
                    .run_require_write
                    .lock()
                    .unwrap()
                    .unwrap_or_else(|| *hub.require_write_base.lock().unwrap());
                // run 边界由 worker 划：预算、工具序号、会话审批规则、取消令牌
                // 全部换成这一份任务自己的，上一任务留下的东西一样带不过来。
                agent.begin_run_with_cancel(Some(task.cancel.clone()));
                let mut hooks = WebHooks {
                    hub: Arc::clone(&hub),
                    task_id: task.id.clone(),
                    auto_yes,
                    ..Default::default()
                };
                // active 在 `take_queued` 里就登记了：认领与"可被停止"之间不留窗口。
                hub.push(Json::obj(vec![
                    ("type", Json::from("task-started")),
                    ("taskId", Json::from(task.id.as_str())),
                ]));
                // 用户正文由 run_turn 在 turn/start 成功落账后通过 on_user 发布。
                // 不能在这里先 push，否则崩溃重启会丢掉输入已建立的脱敏边界。
                let report = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    agent.run_turn(&task.text, &mut hooks)
                })) {
                    Ok(report) => report,
                    Err(_) => {
                        // 一个坏工具/坏插件/坏模型输出不能把整个 worker 带走。
                        // 清理 active/approval/busy，留下事件，继续接下一轮。
                        hooks.flush_pending_delta();
                        *hub_lock(&hub.active) = None;
                        hub.clear_approval();
                        hub.busy.store(false, Ordering::SeqCst);
                        hub.push(Json::obj(vec![
                            ("type", Json::from("error")),
                            ("taskId", Json::from(task.id.as_str())),
                            ("message", Json::from("worker panicked; turn aborted")),
                        ]));
                        continue;
                    }
                };
                // 模型报错/取消/panic 可能没有 on_assistant 或 model/response 边界；
                // 未发布的增量仍须整体脱敏后再补发，不能悄悄丢掉或留到下一轮。
                hooks.flush_pending_delta();
                *hub_lock(&hub.active) = None;
                // 这一轮结束后不该再有人能回答它的审批
                hub.clear_approval();
                match report {
                    Ok(report) => hub.push(Json::obj(vec![
                        ("type", Json::from("turn")),
                        ("taskId", Json::from(task.id.as_str())),
                        ("reason", Json::from(report.reason.as_str())),
                        ("steps", Json::from(report.steps)),
                        ("calls", Json::from(report.tool_calls)),
                    ])),
                    Err(e) => hub.push(Json::obj(vec![
                        ("type", Json::from("error")),
                        ("taskId", Json::from(task.id.as_str())),
                        ("message", Json::from(e.to_string())),
                    ])),
                }
                hub.busy.store(false, Ordering::SeqCst);
            }
        });
    }

    let listener = TcpListener::bind(addr).map_err(|e| format!("监听 {} 失败: {}", addr, e))?;
    if hub.token.is_empty() {
        println!("UI 已启动  http://{}", addr);
        // 受信代理模式下"本机任何程序都能调用"不再成立：没有代理密钥什么都拿不到。
        if hub.trusted_proxy.is_some() {
            println!("鉴权       无 token；受信代理要求 X-UI-Proxy-Secret + X-UI-* 身份头");
        } else {
            println!("鉴权       已关闭（--token off）：本机任何程序都能调用");
        }
    } else {
        println!("UI 已启动  http://{}/?t={}", addr, hub.token);
        println!("鉴权       需要 token：首次带 ?t= 打开，之后浏览器用 Cookie");
    }
    // 这里印的是本机终端，不是页面：路径要印真的。「不给绝对路径」那条约束
    // 属于 HTTP 响应（agent_workspace_hint 的原始理由），启动横幅照抄它只会让人
    // 看不到自己到底在哪个工作区上开审批。
    println!("工作区     {}", hub.workspace.display());
    if let Some(proxy) = hub.trusted_proxy.as_deref() {
        // 只报来源、不报密钥：终端截图和 CI 日志都算会流出去的地方。
        println!("受信代理   {}（要求 X-UI-Proxy-Secret；密钥不打印）", proxy);
    }
    println!("Ctrl-C 退出");

    for stream in listener.incoming() {
        let stream = match stream {
            Ok(s) => s,
            Err(_) => continue,
        };
        let hub = Arc::clone(&hub);
        let task_tx = task_tx.clone();
        std::thread::spawn(move || {
            let _ = handle(stream, hub, task_tx);
        });
    }
    Ok(())
}

/// `/api/file` 与 `/api/tree` 共用的路径校验：URL 解码 → 拒绝绝对路径与危险目录段 →
/// canonicalize → 结果必须仍在工作区内。返回（解码后的相对路径，绝对路径）。
///
/// 只过滤 `..` 不够：`/etc` 是绝对路径（`Path::join` 遇到绝对路径会整个替换根），
/// 符号链接还能把工作区里的名字指到外面；这两类都靠 canonicalize + `starts_with` 兜住。
fn resolve_in_workspace(
    workspace: &std::path::Path,
    raw: &str,
) -> Result<(String, std::path::PathBuf), String> {
    let rel = pct_decode(raw);
    let blocked = rel
        .split(|c| c == '/' || c == '\\')
        .any(is_blocked_component);
    if rel.starts_with('/') || rel.starts_with('\\') || blocked {
        return Err("路径不允许".to_string());
    }
    let root = std::fs::canonicalize(workspace).map_err(|_| "工作区不可读".to_string())?;
    let path = std::fs::canonicalize(root.join(&rel)).map_err(|_| "路径不存在".to_string())?;
    if !path.starts_with(&root) {
        return Err("路径越界".to_string());
    }
    // 名字过滤看的是 URL 里的段，符号链接能把一个安全名字指到受保护目录
    // （`notes/link -> ../secrets`）。canonicalize 之后必须按真实路径再判一次，
    // 判据和工具侧共用同一个函数；target/node_modules 的展示阻断也同样穿透别名。
    if real_path_has_blocked_component(&root, &path)
        || ui_core::protected::is_private_path(&root, &path)
    {
        return Err("路径不允许".to_string());
    }
    Ok((rel, path))
}

/// 实验室包名必须是工作区下的单段目录名（解码后）。
///
/// `resolve_in_workspace` 已经挡住越界与反斜杠；这里再限制为单段，保持
/// 「name 是包名，不是包内路径」的接口语义。
fn valid_bundle_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains('/') && !name.contains('\\')
}

/// `/api/lab/run` 的 shell 平台。
///
/// 抽成显式参数后，Windows 分支不必真的在 Windows 上跑也能被单测断言。
/// `current()` 只决定**当前进程**用哪一支，不参与命令构造逻辑。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LabShellPlatform {
    Windows,
    Unix,
}

impl LabShellPlatform {
    const fn current() -> LabShellPlatform {
        if cfg!(windows) {
            LabShellPlatform::Windows
        } else {
            LabShellPlatform::Unix
        }
    }
}

/// 纯构造器：只返回「程序 + 参数」，不碰进程状态，便于单测直接断言。
///
/// Windows 走 `cmd /C <command>`（没有 `sh`），其他平台走 `sh -c <command>`。
/// 命令原文原样作为**一个**参数传入，不在这里做二次引号/转义。
fn lab_shell_invocation(platform: LabShellPlatform, command: &str) -> (&'static str, Vec<String>) {
    match platform {
        LabShellPlatform::Windows => ("cmd", vec!["/C".to_string(), command.to_string()]),
        LabShellPlatform::Unix => ("sh", vec!["-c".to_string(), command.to_string()]),
    }
}

/// `/api/lab/run` 的 shell 选择：Windows 用 `cmd /C`，其他平台 `sh -c`。
fn lab_shell_command(command: &str) -> std::process::Command {
    let (program, args) = lab_shell_invocation(LabShellPlatform::current(), command);
    let mut cmd = std::process::Command::new(program);
    cmd.args(args);
    cmd
}

/// 不展示、也不允许直达的目录名。大小写不敏感：Windows 文件系统本身不区分大小写，
/// 只挡小写 `secrets` 等于没挡（`Secrets/` 照样能读）。
fn is_blocked_component(name: &str) -> bool {
    // 安全边界与工具侧共用 ui-core::protected 那一份清单（默认三项 +
    // `--private` 追加）：浏览器里能直达的目录不该比模型能读到的更宽，
    // 否则 `/api/file?path=.ui/journal.jsonl` 就是一条绕过策略层、
    // 把整轮提示词和工具结果捞出去的旁路。清单本身大小写不敏感。
    if name == ".." || ui_core::protected::is_private_dir_name(name) {
        return true;
    }
    // 这两个只是展示噪音（构建产物、依赖树），不是隐私边界。
    name.eq_ignore_ascii_case("target") || name.eq_ignore_ascii_case("node_modules")
}

/// canonicalize 之后仍要按真实路径的目录段判一次：`alias -> target` 的名字
/// 本身安全，但点击它必须和直接写 `target/...` 得到同样的拒绝结果。
fn real_path_has_blocked_component(workspace: &std::path::Path, path: &std::path::Path) -> bool {
    let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let rel = real.strip_prefix(workspace).unwrap_or(&real);
    rel.components().any(|component| match component {
        std::path::Component::Normal(name) => {
            name.to_str().map(is_blocked_component).unwrap_or(false)
        }
        _ => false,
    })
}

/// 列目录时这个条目要不要藏起来。
///
/// 名字能判的先按名字判（默认清单与单段声明都是名字型的），只有人追加过
/// 声明时才补一次完整路径判定——`--private vendor/keys` 这种多段声明按
/// 名字永远排不掉，浏览器里就会露出一个能点进去的 `keys/`。工具侧的
/// `walk` 已经按同一形状做了，两边不一致的话「看得见」和「读得到」就分家了。
fn blocked_entry(workspace: &std::path::Path, path: &std::path::Path, name: &str) -> bool {
    is_blocked_component(name)
        // 别名名字安全但真实路径落在 target/node_modules 时，列表里也不能露出入口。
        || real_path_has_blocked_component(workspace, path)
        // 文件级敏感名（`.env*`、私钥、证书）与工具读入口共用一份清单：
        // 浏览器里能看见的名字不该比模型能读到的更宽。按真实名字判，所以
        // `looks-safe.txt -> .env` 这类别名也不会出现在列表里。
        || ui_core::protected::is_sensitive_read_path(path)
        || (ui_core::protected::has_declarations()
            && ui_core::protected::is_private_path(workspace, path))
}

fn handle(mut stream: TcpStream, hub: Arc<Hub>, task_tx: Sender<WebTask>) -> std::io::Result<()> {
    let peer = stream.peer_addr().ok().map(|a| a.ip());
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(());
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    // 路由只看路径：查询串留给页面自己（例如 ?shot=1）
    let raw_path = parts.next().unwrap_or("/").to_string();
    let path = raw_path.split('?').next().unwrap_or("/").to_string();

    let mut content_length = 0usize;
    let mut headers: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 {
            break;
        }
        let h = header.trim();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
        if let Some(rest) = h.to_ascii_lowercase().strip_prefix("content-length:") {
            content_length = rest.trim().parse().unwrap_or(0);
        }
    }

    if content_length > MAX_BODY {
        // 超限就直接拒绝：既不分配 content_length 大小的 Vec，也不把正文读进来。
        // 连接随后关闭（Connection: close + drop），客户端不会把余下正文灌进来。
        let body = "payload too large\n";
        let head = format!(
            "HTTP/1.1 413 Payload Too Large\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes())?;
        stream.write_all(body.as_bytes())?;
        return stream.flush();
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader.read_exact(&mut body)?;
    }
    let body = String::from_utf8_lossy(&body).to_string();

    // 查询串：`since=<seq>` 用于断线重连只补新事件
    let query = raw_path.split_once('?').map(|(_, q)| q).unwrap_or("");
    // 受信代理共享密钥：受信代理模式下**所有**请求都要带对，包括页面、快照与
    // `/api/ready`。只挡 `/api/*` 会让同机进程照样打开聊天页、看到工作区内容。
    // 密钥不对就 401，且不再往下解析身份头——伪造 `X-UI-Roles` 到不了角色判定。
    if hub.trusted_proxy.is_some() && !proxy_secret_ok(&hub, &headers) {
        return unauthorized(&mut stream, path.starts_with("/api"));
    }
    let actor = actor_from(&hub, &headers, peer).map(|a| apply_user_mapping(&hub, a));

    // 停用账号是"身份通过但账号不可用"：不是降成 viewer，而是所有请求 403。
    // 放在权限矩阵判定之前，避免停用用户还能读 `/api/reviews` 或管理面页面。
    if actor.as_ref().map(|a| a.disabled).unwrap_or(false) {
        return disabled_account(&mut stream, path.starts_with("/api/"));
    }

    // 用户存储损坏：不猜"谁被停用"，所有 API 一律 503（与 RBAC 损坏同一条规矩）。
    // 启动时已经拒绝过这种状态；这里覆盖"运行期被换掉"以及测试直接搭出来的 hub。
    if hub.trusted_proxy.is_some() && path.starts_with("/api/") {
        if let UsersConfig::Invalid(e) = &*hub_lock(&hub.users) {
            return json_response_status(
                &mut stream,
                "503 Service Unavailable",
                &error_body(&format!("用户存储不可用（fail closed）：{}", e)),
            );
        }
    }

    // CSRF：Cookie 是 SameSite=Lax，但 Lax 只保证 same-site，不保证 same-origin；
    // 127.0.0.1 上另一个端口的页面也能带 Cookie 发简单 POST。浏览器会自动带
    // Origin / Sec-Fetch-Site，必须在这里拒绝跨源写请求。
    if method != "GET" && method != "HEAD" && !same_origin_request(&headers) {
        return json_response_status(
            &mut stream,
            "403 Forbidden",
            "{\"ok\":false,\"error\":\"cross-origin request rejected\"}",
        );
    }

    // ── 鉴权 ──
    // 绑的是 127.0.0.1，局域网进不来；真正的威胁是「本机其它程序」和
    // 「你浏览器里访问的恶意网页能 POST 到 localhost」。所以默认要求 token。
    if !hub.token.is_empty() {
        let bearer = cookie_token_ok(&headers, &hub.token);
        let from_query = query_token_ok(query, &hub.token);
        if !bearer && !from_query {
            return unauthorized(&mut stream, path.starts_with("/api"));
        }
        if from_query && !bearer {
            // 首次带 ?t= 进来：种 Cookie 并跳回同路径，URL 里不留 token
            let set = format!(
                "HTTP/1.1 303 See Other\r\nLocation: {}\r\nSet-Cookie: ui_token={}; Path=/; HttpOnly; SameSite=Lax\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                path, hub.token
            );
            return stream.write_all(set.as_bytes());
        }
    }

    // 管理面没有 actor 就 401：即使本地单用户模式也不给匿名改权限的机会。
    if path.starts_with("/api/admin/") && actor.is_none() {
        return unauthorized(&mut stream, true);
    }

    if hub.trusted_proxy.is_some() && path.starts_with("/api/") && path != "/api/ready" {
        let Some(actor) = actor.as_ref() else {
            return unauthorized(&mut stream, true);
        };
        let perms = {
            let cfg = hub_lock(&hub.rbac);
            match &*cfg {
                RbacConfig::Valid(rbac) => actor.perms(rbac),
                RbacConfig::Invalid(e) => {
                    let message = format!("RBAC 配置不可用：{}", e);
                    return json_response_status(
                        &mut stream,
                        "503 Service Unavailable",
                        &Json::obj(vec![
                            ("ok", Json::Bool(false)),
                            ("error", Json::from(message)),
                        ])
                        .to_compact(),
                    );
                }
            }
        };
        match path.as_str() {
            "/api/admin/rbac" => {
                if method != "GET" {
                    return json_response_status(
                        &mut stream,
                        "405 Method Not Allowed",
                        "{\"ok\":false,\"error\":\"GET only\"}",
                    );
                }
                if !(perms.audit || perms.manage) {
                    return json_response_status(
                        &mut stream,
                        "403 Forbidden",
                        "{\"ok\":false,\"error\":\"读取 RBAC 需要 audit 或 manage\"}",
                    );
                }
            }
            "/api/admin/roles" => {
                if method != "PUT" {
                    return json_response_status(
                        &mut stream,
                        "405 Method Not Allowed",
                        "{\"ok\":false,\"error\":\"PUT only\"}",
                    );
                }
                if !perms.owner {
                    return json_response_status(
                        &mut stream,
                        "403 Forbidden",
                        "{\"ok\":false,\"error\":\"只有 owner 能修改角色矩阵\"}",
                    );
                }
            }
            "/api/admin/users" => {
                if method == "GET" {
                    if !(perms.audit || perms.manage) {
                        return json_response_status(
                            &mut stream,
                            "403 Forbidden",
                            "{\"ok\":false,\"error\":\"读取用户列表需要 audit 或 manage\"}",
                        );
                    }
                } else if method == "PUT" || method == "DELETE" {
                    if !perms.manage {
                        return json_response_status(
                            &mut stream,
                            "403 Forbidden",
                            "{\"ok\":false,\"error\":\"修改用户需要 manage\"}",
                        );
                    }
                } else {
                    return json_response_status(
                        &mut stream,
                        "405 Method Not Allowed",
                        "{\"ok\":false,\"error\":\"GET/PUT/DELETE only\"}",
                    );
                }
            }
            _ => {
                if method != "GET" && !perms.write {
                    return json_response_status(
                        &mut stream,
                        "403 Forbidden",
                        "{\"ok\":false,\"error\":\"当前角色没有写权限\"}",
                    );
                }
                if path == "/api/reviews" && !(perms.write || perms.audit) {
                    return json_response_status(
                        &mut stream,
                        "403 Forbidden",
                        "{\"ok\":false,\"error\":\"当前角色没有审计权限\"}",
                    );
                }
                if path == "/api/audit/export" && !perms.audit {
                    return json_response_status(
                        &mut stream,
                        "403 Forbidden",
                        "{\"ok\":false,\"error\":\"audit export 需要 auditor/admin\"}",
                    );
                }
            }
        }
    }

    match (method.as_str(), path.as_str()) {
        ("GET", "/") => html(&mut stream, APP_HTML),
        ("GET", "/app") => html(&mut stream, APP_HTML),
        ("GET", "/advanced") => html(&mut stream, CHAT_HTML),
        ("GET", "/admin") => html(&mut stream, ADMIN_HTML),
        ("GET", "/app.css") => asset(&mut stream, APP_CSS.as_bytes(), "text/css; charset=utf-8"),
        ("GET", "/app.js") => asset(&mut stream, APP_JS.as_bytes(), "text/javascript; charset=utf-8"),
        // 背景板：GPT 生成后压成 JPEG，80KB 左右；随二进制走，不依赖外部 CDN。
        ("GET", "/bg/dark.jpg") => image(&mut stream, BG_DARK, "image/jpeg"),
        ("GET", "/bg/light.jpg") => image(&mut stream, BG_LIGHT, "image/jpeg"),
        // 静态快照：事件内嵌，不开 SSE。可分享、可截图、可离线打开。
        ("GET", "/snapshot") => {
            let limit = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("limit="))
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|n| *n > 0);
            let page = snapshot_page(&hub, limit);
            html(&mut stream, &page)
        }
        ("GET", "/api/ready") => {
            let payload = hub.ready.lock().unwrap().clone().unwrap_or(Json::Null);
            let mut with_splash = payload;
            with_splash.set("splash", Json::Bool(hub.splash.load(Ordering::SeqCst)));
            ui_core::secrets::redact_json(&mut with_splash);
            json_response(&mut stream, &with_splash.to_compact())
        }
        // 侧栏用的元信息：工具、技能、模式、工作区根
        ("POST", "/api/project/open") => {
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            let raw = value.str_at("path").unwrap_or("").trim().to_string();
            if raw.is_empty() {
                return json_response_status(
                    &mut stream,
                    "400 Bad Request",
                    "{\"ok\":false,\"error\":\"path required\"}",
                );
            }
            let raw_path = if std::path::Path::new(&raw).is_absolute() {
                raw
            } else {
                hub.workspace.join(raw).to_string_lossy().to_string()
            };
            match open_project_url(
                &raw_path,
                &hub.token,
                hub.trusted_proxy.is_some(),
                hub.project_root.as_deref(),
                &hub.project_children,
            ) {
                Ok(url) => json_response(
                    &mut stream,
                    &Json::obj(vec![("ok", Json::Bool(true)), ("url", Json::from(url.as_str()))])
                        .to_compact(),
                ),
                Err(e) => json_response_status(
                    &mut stream,
                    "400 Bad Request",
                    &Json::obj(vec![("ok", Json::Bool(false)), ("error", Json::from(e))])
                        .to_compact(),
                ),
            }
        }
        ("GET", "/api/providers") => {
            let path = providers::default_path(&hub.workspace);
            let out = if !path.exists() {
                Json::obj(vec![
                    ("available", Json::Arr(Vec::new())),
                    ("default", Json::Null),
                    ("current", Json::Null),
                ])
            } else {
                match providers::Registry::load(&path) {
                    Ok(reg) => {
                        let available = reg
                            .providers
                            .iter()
                            .map(|p| {
                                Json::obj(vec![
                                    ("name", Json::from(p.name.as_str())),
                                    ("model", Json::from(p.model.as_str())),
                                ])
                            })
                            .collect();
                        let current = hub
                            .run_provider
                            .lock()
                            .unwrap()
                            .clone()
                            .unwrap_or_else(|| reg.default.clone());
                        Json::obj(vec![
                            ("available", Json::Arr(available)),
                            ("default", Json::from(reg.default.as_str())),
                            ("current", Json::from(current.as_str())),
                        ])
                    }
                    Err(e) => Json::obj(vec![
                        ("available", Json::Arr(Vec::new())),
                        ("default", Json::Null),
                        ("current", Json::Null),
                        ("error", Json::from(e)),
                    ]),
                }
            };
            json_response(&mut stream, &out.to_compact())
        }
        ("GET", "/api/meta") => {
            let ready = hub.ready.lock().unwrap().clone().unwrap_or(Json::Null);
            let tools = ui_core::tools::registry()
                .iter()
                .map(|t| {
                    Json::obj(vec![
                        ("name", Json::from(t.name)),
                        ("summary", Json::from(t.summary)),
                        ("category", Json::from(ui_core::tools::category(t.name))),
                    ])
                })
                .collect::<Vec<_>>();
            let ws = ready.str_at("workspace").unwrap_or("");
            let skills = ui_core::skill::Catalog::discover(std::path::Path::new(ws))
                .skills
                .iter()
                .map(|s| {
                    Json::obj(vec![
                        ("name", Json::from(s.name.as_str())),
                        ("description", Json::from(s.description.as_str())),
                    ])
                })
                .collect::<Vec<_>>();
            let mut meta = Json::obj(vec![
                ("model", Json::from(ready.str_at("model").unwrap_or(""))),
                ("workspace", Json::from(ws)),
                ("budget", ready.get("budget").cloned().unwrap_or(Json::Null)),
                ("tools", Json::Arr(tools)),
                ("skills", Json::Arr(skills)),
            ]);
            ui_core::secrets::redact_json(&mut meta);
            json_response(&mut stream, &meta.to_compact())
        }
        // 工作区文件树（只读）：与 /api/file 共用同一套路径校验。
        // 以前只挡 `..`，于是 `?path=/etc` 能列宿主机目录、`?path=secrets` 能列密钥目录。
        ("GET", "/api/tree") => {
            let ready = hub.ready.lock().unwrap().clone().unwrap_or(Json::Null);
            let root = std::path::PathBuf::from(ready.str_at("workspace").unwrap_or(""));
            let raw = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("path="))
                .unwrap_or("");
            let (rel, dir) = match resolve_in_workspace(&root, raw) {
                Ok(v) => v,
                Err(e) => return tree_error(&mut stream, &e),
            };
            let mut entries: Vec<Json> = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&dir) {
                // 隐私判定按「相对工作区的连续段」做，所以基准必须是
                // canonicalize 过的工作区：拿没解析过的 ready.workspace 去
                // strip_prefix 会失败，整条绝对路径就被当成一串目录名扫了。
                let ws_root = std::fs::canonicalize(&root).unwrap_or(root.clone());
                for e in rd.flatten().take(300) {
                    let name = e.file_name().to_string_lossy().to_string();
                    // 不展示 .git/target/node_modules/.ui/secrets（名字本身也是信息）
                    if blocked_entry(&ws_root, &e.path(), &name) {
                        continue;
                    }
                    let meta = e.metadata().ok();
                    entries.push(Json::obj(vec![
                        ("name", Json::from(name.as_str())),
                        (
                            "dir",
                            Json::Bool(meta.as_ref().map(|m| m.is_dir()).unwrap_or(false)),
                        ),
                        (
                            "size",
                            Json::from(meta.as_ref().map(|m| m.len()).unwrap_or(0)),
                        ),
                    ]));
                }
            }
            entries.sort_by(|a, b| {
                let ad = a.bool_at("dir") == Some(true);
                let bd = b.bool_at("dir") == Some(true);
                bd.cmp(&ad).then_with(|| {
                    a.str_at("name")
                        .unwrap_or("")
                        .cmp(b.str_at("name").unwrap_or(""))
                })
            });
            let out = Json::obj(vec![
                ("path", Json::from(rel.as_str())),
                ("entries", Json::Arr(entries)),
            ]);
            json_response(&mut stream, &out.to_compact())
        }
        // 工作区文件保存：用户手动编辑，仅允许已有非敏感文件；同时写入当前会话审计日志。
        ("POST", "/api/file") => {
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            let raw = value.str_at("path").unwrap_or("").trim().to_string();
            let content = value.str_at("content").unwrap_or("").to_string();
            if raw.is_empty() {
                return file_error(&mut stream, "path required");
            }
            if content.len() > 2 * 1024 * 1024 {
                return json_response_status(&mut stream, "413 Payload Too Large", "{\"ok\":false,\"error\":\"文件超过 2 MB，不通过网页保存\"}");
            }
            let ready = hub.ready.lock().unwrap().clone().unwrap_or(Json::Null);
            let root = std::path::PathBuf::from(ready.str_at("workspace").unwrap_or(""));
            let (rel, path) = match resolve_in_workspace(&root, &raw) {
                Ok((rel, path)) if !rel.is_empty() && path.is_file() => (rel, path),
                Ok(_) => return file_error(&mut stream, "路径越界或不是已有文件"),
                Err(e) => return file_error(&mut stream, &e),
            };
            if ui_core::protected::is_sensitive_read_path(&path)
                || ui_core::protected::is_protected_path(&root, &path)
            {
                return file_forbidden(&mut stream, "敏感或受保护文件不允许通过网页保存");
            }
            if let Err(e) = std::fs::write(&path, content.as_bytes()) {
                return json_response_status(&mut stream, "500 Internal Server Error", &Json::obj(vec![("ok", Json::Bool(false)), ("error", Json::from(format!("保存失败: {}", e)))]).to_compact());
            }
            let session = hub.session.lock().unwrap().clone();
            let journal_path = session_file(&hub.workspace, &session);
            if let Ok(mut journal) = ui_core::Journal::open(&journal_path) {
                let _ = journal.append("file/user-save", Json::obj(vec![
                    ("path", Json::from(rel.as_str())),
                    ("bytes", Json::from(content.len() as u64)),
                ]));
            }
            json_response(&mut stream, &Json::obj(vec![
                ("ok", Json::Bool(true)),
                ("path", Json::from(rel.as_str())),
                ("bytes", Json::from(content.len() as u64)),
            ]).to_compact())
        }
        // 工作区文件预览：只读、限 512 KB；路径校验与 /api/tree 完全共用。
        ("GET", "/api/file") => {
            let ready = hub.ready.lock().unwrap().clone().unwrap_or(Json::Null);
            let root = std::path::PathBuf::from(ready.str_at("workspace").unwrap_or(""));
            let raw = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("path="))
                .unwrap_or("");
            let (rel, path) = match resolve_in_workspace(&root, raw) {
                Ok((rel, path)) if !rel.is_empty() && path.is_file() => (rel, path),
                Ok(_) => return file_error(&mut stream, "路径越界或不是文件"),
                Err(e) => return file_error(&mut stream, &e),
            };
            // 文件级敏感名（`.env*`、私钥、证书）不给预览：判据与工具读入口
            // 共用 `is_sensitive_read_path`，所以 `notes.txt -> .env` 这种别名
            // 也按真实名字挡住。这里用 403 而不是「200 + error」：这不是
            // 「没找到」，是策略拒绝。
            if ui_core::protected::is_sensitive_read_path(&path) {
                return file_forbidden(&mut stream, "敏感文件不允许预览");
            }
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let truncated = size > 512 * 1024;
            let mut bytes = Vec::new();
            if let Ok(f) = std::fs::File::open(&path) {
                let _ = f.take(512 * 1024).read_to_end(&mut bytes);
            }
            let binary = bytes.contains(&0);
            let text = if binary {
                String::new()
            } else {
                String::from_utf8_lossy(&bytes).to_string()
            };
            let out = Json::obj(vec![
                ("ok", Json::Bool(true)),
                ("path", Json::from(rel.as_str())),
                ("bytes", Json::from(size)),
                ("truncated", Json::Bool(truncated)),
                ("binary", Json::Bool(binary)),
                ("text", Json::from(text.as_str())),
            ]);
            json_response(&mut stream, &out.to_compact())
        }
        // 实验室：列出实验包并逐个校验（校验逻辑与 CLI 共用 ui-cli/src/lab.rs）
        ("GET", "/api/lab/bundles") => {
            let list = crate::lab::list_bundles(&hub.bundles);
            let out = Json::obj(vec![
                (
                    "root",
                    Json::from(hub.bundles.to_string_lossy().to_string()),
                ),
                ("bundles", Json::Arr(list)),
            ]);
            json_response(&mut stream, &out.to_compact())
        }
        // 实验室：读某个包的 report.md（只允许包名，不允许路径）
        ("GET", path_) if path_.starts_with("/api/lab/report") => {
            let raw = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("name="))
                .unwrap_or("");
            // 与 /api/file、/api/tree 共用同一套路径校验：URL 解码、绝对路径、
            // Windows 反斜杠、`..`、符号链接越界都要挡住。这里再只接受单段
            // 包名，避免 `exp/sub` 这类“包内路径”绕过包边界的语义。
            let (name, dir) = match resolve_in_workspace(&hub.bundles, raw) {
                Ok((rel, dir)) if valid_bundle_name(&rel) && dir.is_dir() => (rel, dir),
                Ok(_) => return json_response(&mut stream, &error_body("非法包名")),
                Err(e) => return json_response(&mut stream, &error_body(&e)),
            };
            let read =
                |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_else(|_| String::new());
            let out = Json::obj(vec![
                ("name", Json::from(name.as_str())),
                ("report", Json::from(read("report.md"))),
                ("meta", Json::from(read("meta.json"))),
                ("claims", Json::from(read("claims.json"))),
            ]);
            json_response(&mut stream, &out.to_compact())
        }
        // 实验室：跑一次（后台执行，结果用 SSE 通知，页面据事件刷新列表）
        ("POST", "/api/lab/run") => {
            if hub.bench.is_none() {
                return json_response(
                    &mut stream,
                    "{\"ok\":false,\"reason\":\"未配置 --bench-cmd\"}",
                );
            }
            if hub
                .lab_busy
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                return json_response(&mut stream, "{\"ok\":false,\"reason\":\"已经在跑了\"}");
            }
            let cmd = hub.bench.clone().unwrap_or_default();
            let hub2 = Arc::clone(&hub);
            hub.push(Json::obj(vec![
                ("type", Json::from("lab-run")),
                ("phase", Json::from("start")),
            ]));
            std::thread::spawn(move || {
                let started = std::time::Instant::now();
                // Windows 没有 `sh`，要显式走 `cmd /C`；其他平台保持 `sh -c`。
                let status = lab_shell_command(&cmd).output();
                let (code, tail) = match status {
                    Ok(out) => {
                        let text = String::from_utf8_lossy(&out.stdout).to_string();
                        let last = text
                            .lines()
                            .filter(|l| !l.trim().is_empty())
                            .last()
                            .unwrap_or("")
                            .to_string();
                        (out.status.code().unwrap_or(-1), last)
                    }
                    Err(e) => (-1, e.to_string()),
                };
                hub2.push(Json::obj(vec![
                    ("type", Json::from("lab-run")),
                    ("phase", Json::from("end")),
                    ("code", Json::from(code)),
                    ("ms", Json::from(started.elapsed().as_millis() as u64)),
                    ("tail", Json::from(tail)),
                ]));
                hub2.lab_busy.store(false, Ordering::SeqCst);
            });
            json_response(&mut stream, "{\"ok\":true}")
        }
        // 会话：列表 / 切换 / 新建
        ("GET", "/api/sessions") => {
            let current = hub.session.lock().unwrap().clone();
            json_response(
                &mut stream,
                &session_list(&hub.workspace, &current).to_compact(),
            )
        }
        ("POST", "/api/session") => {
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            let name = value.str_at("name").unwrap_or("").to_string();
            if !valid_session(&name) {
                return json_response(&mut stream, "{\"ok\":false,\"reason\":\"非法会话名\"}");
            }
            if !session_file(&hub.workspace, &name).exists() && name != "default" {
                return json_response(&mut stream, "{\"ok\":false,\"reason\":\"会话不存在\"}");
            }
            *hub.pending_session.lock().unwrap() = Some(name.clone());
            // 唤醒 worker：空闲时立即切；忙时排到当前任务之后。
            let _ = task_tx.send(Hub::wake_signal());
            json_response(&mut stream, "{\"ok\":true}")
        }
        ("POST", "/api/session/new") => {
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            let name = value.str_at("name").unwrap_or("").to_string();
            if !valid_session(&name) {
                return json_response(&mut stream, "{\"ok\":false,\"reason\":\"非法会话名\"}");
            }
            let path = session_file(&hub.workspace, &name);
            if path.exists() {
                return json_response(&mut stream, "{\"ok\":false,\"reason\":\"会话已存在\"}");
            }
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path);
            *hub.pending_session.lock().unwrap() = Some(name);
            json_response(&mut stream, "{\"ok\":true}")
        }
        ("POST", "/api/session/archive") => {
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            let name = value.str_at("name").unwrap_or("").to_string();
            if !valid_session(&name) {
                return json_response(&mut stream, "{\"ok\":false,\"reason\":\"非法会话名\"}");
            }
            let current = hub.session.lock().unwrap().clone();
            if name == "default" || name == current {
                return json_response(
                    &mut stream,
                    "{\"ok\":false,\"reason\":\"不能归档当前会话或 default\"}",
                );
            }
            let path = session_file(&hub.workspace, &name);
            if !path.exists() {
                return json_response(&mut stream, "{\"ok\":false,\"reason\":\"会话不存在\"}");
            }
            let pending = hub.pending_session.lock().unwrap().clone();
            let active = hub.active.lock().unwrap().as_ref().map(|t| t.session.clone());
            let queued = hub.queue.lock().unwrap().iter().any(|t| t.session == name);
            if pending.as_deref() == Some(name.as_str())
                || active.as_deref() == Some(name.as_str())
                || queued
            {
                return json_response(
                    &mut stream,
                    "{\"ok\":false,\"reason\":\"会话仍有待切换或排队任务，不能归档\"}",
                );
            }
            let archive = hub.workspace.join(".ui").join("archive").join("sessions");
            if let Err(e) = std::fs::create_dir_all(&archive) {
                return json_response_status(
                    &mut stream,
                    "500 Internal Server Error",
                    &Json::obj(vec![
                        ("ok", Json::Bool(false)),
                        ("reason", Json::from(format!("创建归档目录失败: {}", e))),
                    ])
                    .to_compact(),
                );
            }
            let mut target = archive.join(format!("{}.jsonl", name));
            if target.exists() {
                target = archive.join(format!("{}-{}.jsonl", name, ui_core::time::now_ms()));
            }
            let state_key = journal_state_key(&path);
            match std::fs::rename(&path, &target) {
                Ok(()) => {
                    hub.redaction_streams.lock().unwrap().remove(&state_key);
                    json_response(
                        &mut stream,
                        &Json::obj(vec![
                            ("ok", Json::Bool(true)),
                            ("archived", Json::from(name.as_str())),
                            ("path", Json::from(target.to_string_lossy().as_ref())),
                        ])
                        .to_compact(),
                    )
                }
                Err(e) => json_response_status(
                    &mut stream,
                    "500 Internal Server Error",
                    &Json::obj(vec![
                        ("ok", Json::Bool(false)),
                        ("reason", Json::from(format!("归档失败: {}", e))),
                    ])
                    .to_compact(),
                ),
            }
        }
        ("GET", "/api/checkpoints") => match ui_core::checkpoint::list(&hub.workspace) {
            Ok(rows) => json_response(&mut stream, &Json::Arr(rows).to_compact()),
            Err(e) => json_response_status(
                &mut stream,
                "500 Internal Server Error",
                &Json::obj(vec![("ok", Json::Bool(false)), ("error", Json::from(e))]).to_compact(),
            ),
        },
        ("GET", "/api/diff") => {
            let cid = query
                .split('&')
                .find_map(|kv| kv.split_once('='))
                .filter(|(k, _)| *k == "checkpoint")
                .map(|(_, v)| v.to_string());
            let result = match cid.as_deref() {
                Some(id) => ui_core::checkpoint::diff(&hub.workspace, Some(id)),
                None => ui_core::checkpoint::diff(&hub.workspace, None),
            };
            match result {
                Ok(report) => json_response(&mut stream, &report.to_json().to_compact()),
                Err(e) => json_response_status(
                    &mut stream,
                    "400 Bad Request",
                    &Json::obj(vec![("ok", Json::Bool(false)), ("error", Json::from(e))])
                        .to_compact(),
                ),
            }
        }
        ("GET", "/api/reviews") => json_response(&mut stream, &review_history(&hub).to_compact()),
        ("GET", "/api/audit/export") => {
            let since = query
                .split('&')
                .find_map(|kv| kv.split_once('='))
                .filter(|(k, _)| *k == "since")
                .and_then(|(_, v)| v.parse::<u64>().ok());
            let limit = query
                .split('&')
                .find_map(|kv| kv.split_once('='))
                .filter(|(k, _)| *k == "limit")
                .and_then(|(_, v)| v.parse::<usize>().ok());
            match audit_export(&hub, since, limit) {
                Ok(out) => json_response(&mut stream, &out.to_compact()),
                Err(e) => json_response_status(
                    &mut stream,
                    "500 Internal Server Error",
                    &Json::obj(vec![("ok", Json::Bool(false)), ("error", Json::from(e))])
                        .to_compact(),
                ),
            }
        }
        // ── 管理 API ──（权限在请求入口按矩阵判定，这里只做校验与落盘）
        ("GET", "/api/admin/rbac") => match effective_state(&hub) {
            Ok((rbac, users, source)) => json_response(
                &mut stream,
                &rbac_payload(&rbac, &users, source).to_compact(),
            ),
            Err(e) => admin_unavailable(&mut stream, &e),
        },
        ("GET", "/api/admin/users") => match effective_state(&hub) {
            Ok((rbac, users, source)) => json_response(
                &mut stream,
                &users_payload(&users, source, &rbac).to_compact(),
            ),
            Err(e) => admin_unavailable(&mut stream, &e),
        },
        ("PUT", "/api/admin/roles") => {
            // 读当前矩阵 → 校验 → intent 审计 → 原子落盘 + 换内存 → 最终审计，
            // 整段持管理写锁。两个 owner 同时提交整表也只会串行执行，不会互相覆盖。
            let _admin_guard = hub_lock(&hub.admin_write);
            let (mut next, users_now, users_source) = match effective_state(&hub) {
                Ok(state) => state,
                Err(e) => return admin_unavailable(&mut stream, &e),
            };
            // 锁内二次鉴权：入口预检通过后、等锁期间可能已被降权。
            if let Err(e) = reauthorize_admin_write(
                &hub,
                actor.as_ref(),
                &next,
                &users_now,
                AdminCapability::Owner,
            ) {
                return json_response_status(&mut stream, "403 Forbidden", &error_body(&e));
            }
            let value = match json::parse(body.trim()) {
                Ok(v) => v,
                Err(e) => {
                    return json_response_status(
                        &mut stream,
                        "400 Bad Request",
                        &error_body(&format!("JSON 解析失败: {}", e)),
                    )
                }
            };
            if let Err(e) = apply_role_update(&mut next, &users_now, &value) {
                return json_response_status(&mut stream, "400 Bad Request", &error_body(&e));
            }
            let actor_id = actor
                .as_ref()
                .map(|a| a.id.clone())
                .unwrap_or_else(|| "unknown".to_string());
            let roles_json = next.to_json().get("roles").cloned().unwrap_or(Json::Null);
            let intent_payload = Json::obj(vec![("roles", roles_json.clone())]);
            let intent_seq =
                match audit_rbac(&hub, "rbac/role-update-intent", &actor_id, intent_payload) {
                    Ok(seq) => seq,
                    Err(e) => {
                        return json_response_status(
                            &mut stream,
                            "500 Internal Server Error",
                            &Json::obj(vec![
                                ("ok", Json::Bool(false)),
                                ("applied", Json::Bool(false)),
                                (
                                    "error",
                                    Json::from(format!(
                                        "角色矩阵未更新：审计 intent 写入失败: {}",
                                        e
                                    )),
                                ),
                            ])
                            .to_compact(),
                        )
                    }
                };
            if let Err(e) = persist_rbac(&hub, &next) {
                let error_audit =
                    audit_admin_update_error(&hub, &actor_id, "roles", intent_seq, &e);
                let mut out = Json::obj(vec![
                    ("ok", Json::Bool(false)),
                    ("applied", Json::Bool(false)),
                    ("intentSeq", Json::from(intent_seq)),
                    ("error", Json::from(format!("角色矩阵未更新：{}", e))),
                ]);
                if let Err(audit_error) = error_audit {
                    out.set(
                        "error",
                        Json::from(format!(
                            "角色矩阵未更新：{}；补写 rbac/update-error 也失败：{}",
                            e, audit_error
                        )),
                    );
                }
                return json_response_status(
                    &mut stream,
                    "500 Internal Server Error",
                    &out.to_compact(),
                );
            }
            match audit_rbac(
                &hub,
                "rbac/role-update",
                &actor_id,
                Json::obj(vec![
                    ("roles", roles_json),
                    ("intentSeq", Json::from(intent_seq)),
                ]),
            ) {
                Ok(seq) => {
                    let mut out = rbac_payload(&next, &users_now, users_source);
                    out.set("ok", Json::Bool(true));
                    out.set("journalSeq", Json::from(seq));
                    out.set("intentSeq", Json::from(intent_seq));
                    json_response(&mut stream, &out.to_compact())
                }
                Err(e) => json_response_status(
                    &mut stream,
                    "500 Internal Server Error",
                    &Json::obj(vec![
                        ("ok", Json::Bool(false)),
                        ("applied", Json::Bool(true)),
                        ("intentSeq", Json::from(intent_seq)),
                        (
                            "error",
                            Json::from(format!("角色矩阵已更新，但审计失败: {}", e)),
                        ),
                    ])
                    .to_compact(),
                ),
            }
        }
        ("PUT", "/api/admin/users") => {
            // 同角色矩阵：读用户表 → 校验 → intent 审计 → 落盘 + 换内存 → 最终审计，
            // 整段持管理写锁。两个管理员并发改不同用户时，后一个看到的必须是前一个
            // 已提交的表，不能各自基于旧快照整表覆盖。
            let _admin_guard = hub_lock(&hub.admin_write);
            let (rbac, users_now, _source) = match effective_state(&hub) {
                Ok(state) => state,
                Err(e) => return admin_unavailable(&mut stream, &e),
            };
            // 锁内二次鉴权：用锁内读到的用户表重算 manage / owner。
            let actor_perms = match reauthorize_admin_write(
                &hub,
                actor.as_ref(),
                &rbac,
                &users_now,
                AdminCapability::Manage,
            ) {
                Ok(perms) => perms,
                Err(e) => {
                    return json_response_status(&mut stream, "403 Forbidden", &error_body(&e))
                }
            };
            let value = match json::parse(body.trim()) {
                Ok(v) => v,
                Err(e) => {
                    return json_response_status(
                        &mut stream,
                        "400 Bad Request",
                        &error_body(&format!("JSON 解析失败: {}", e)),
                    )
                }
            };
            if let Json::Obj(fields) = &value {
                if let Some((key, _)) = fields
                    .iter()
                    .find(|(k, _)| !matches!(k.as_str(), "id" | "role" | "disabled" | "display"))
                {
                    return json_response_status(
                        &mut stream,
                        "400 Bad Request",
                        &error_body(&format!(
                            "未知字段 {}（只允许 id/role/disabled/display）",
                            key
                        )),
                    );
                }
            }
            let id = match value.get("id").and_then(Json::as_str) {
                Some(s) => s.trim().to_string(),
                None => {
                    return json_response_status(
                        &mut stream,
                        "400 Bad Request",
                        &error_body("缺少字符串字段 id"),
                    )
                }
            };
            if !valid_user_id(&id) {
                return json_response_status(
                    &mut stream,
                    "400 Bad Request",
                    &error_body("非法用户 id（1..=256，不能含控制字符）"),
                );
            }
            let existing = users_now.get(&id).cloned();
            let role = match value.get("role") {
                // 不改角色、只改 disabled/display 的局部更新：角色沿用现有记录。
                None => match &existing {
                    Some(user) => user.role.clone(),
                    None => {
                        return json_response_status(
                            &mut stream,
                            "400 Bad Request",
                            &error_body("新增用户必须给 role"),
                        )
                    }
                },
                Some(Json::Str(s)) => s.trim().to_ascii_lowercase(),
                Some(_) => {
                    return json_response_status(
                        &mut stream,
                        "400 Bad Request",
                        &error_body("role 必须是字符串（空串 = 删除，等价于 DELETE）"),
                    )
                }
            };
            // "owner 归 owner 管"：授予 owner、改 owner 的记录、把 owner 撤掉，
            // 三种都必须 owner 本人操作；manage 不够。
            let touches_owner = role == "owner"
                || existing
                    .as_ref()
                    .map(|u| u.role == "owner")
                    .unwrap_or(false);
            if touches_owner && !actor_perms.owner {
                return json_response_status(
                    &mut stream,
                    "403 Forbidden",
                    &error_body("只有 owner 能授予/修改/撤销 owner（manage 不够）"),
                );
            }
            let mut next = UsersStore {
                source: UsersSource::File,
                users: users_now.clone(),
            };
            let action;
            if role.is_empty() {
                // 兼容 M6 旧行为：`role:""` 等于删除映射；新代码请用 DELETE。
                if next.users.remove(&id).is_none() {
                    return json_response_status(
                        &mut stream,
                        "404 Not Found",
                        &error_body("用户不存在"),
                    );
                }
                action = "revoke";
            } else {
                if !rbac.roles.contains_key(&role) {
                    return json_response_status(
                        &mut stream,
                        "400 Bad Request",
                        &error_body(&format!("未知角色 {}（先写角色矩阵）", role)),
                    );
                }
                let disabled = match value.get("disabled") {
                    None => existing.as_ref().map(|u| u.disabled).unwrap_or(false),
                    Some(Json::Bool(b)) => *b,
                    Some(_) => {
                        return json_response_status(
                            &mut stream,
                            "400 Bad Request",
                            &error_body("disabled 必须是布尔值"),
                        )
                    }
                };
                let display = match value.get("display") {
                    None => existing.as_ref().and_then(|u| u.display.clone()),
                    Some(Json::Null) => None,
                    Some(Json::Str(s)) => {
                        let text = s.trim();
                        if text.is_empty() {
                            None
                        } else {
                            if let Err(e) = valid_display(text) {
                                return json_response_status(
                                    &mut stream,
                                    "400 Bad Request",
                                    &error_body(&e),
                                );
                            }
                            Some(text.to_string())
                        }
                    }
                    Some(_) => {
                        return json_response_status(
                            &mut stream,
                            "400 Bad Request",
                            &error_body("display 必须是字符串或 null"),
                        )
                    }
                };
                let was_disabled = existing.as_ref().map(|u| u.disabled).unwrap_or(false);
                let existed = existing.is_some();
                next.users.insert(
                    id.clone(),
                    UserRecord {
                        id: id.clone(),
                        role: role.clone(),
                        disabled,
                        display,
                    },
                );
                action = if !existed {
                    "add"
                } else if disabled && !was_disabled {
                    "disable"
                } else if !disabled && was_disabled {
                    "enable"
                } else {
                    "update"
                };
            }
            let actor_id = actor
                .as_ref()
                .map(|a| a.id.clone())
                .unwrap_or_else(|| "unknown".to_string());
            let mut payload = Json::obj(vec![
                ("id", Json::from(id.as_str())),
                ("role", Json::from(role.as_str())),
                ("action", Json::from(action)),
            ]);
            if let Some(record) = next.users.get(&id) {
                payload.set("disabled", Json::Bool(record.disabled));
                if let Some(display) = &record.display {
                    payload.set("display", Json::from(display.as_str()));
                }
            }
            let intent_seq =
                match audit_rbac(&hub, "rbac/user-update-intent", &actor_id, payload.clone()) {
                    Ok(seq) => seq,
                    Err(e) => {
                        return json_response_status(
                            &mut stream,
                            "500 Internal Server Error",
                            &Json::obj(vec![
                                ("ok", Json::Bool(false)),
                                ("applied", Json::Bool(false)),
                                (
                                    "error",
                                    Json::from(format!(
                                        "用户表未更新：审计 intent 写入失败: {}",
                                        e
                                    )),
                                ),
                            ])
                            .to_compact(),
                        )
                    }
                };
            if let Err(e) = persist_users(&hub, &next) {
                let error_audit =
                    audit_admin_update_error(&hub, &actor_id, "users", intent_seq, &e);
                let mut out = Json::obj(vec![
                    ("ok", Json::Bool(false)),
                    ("applied", Json::Bool(false)),
                    ("intentSeq", Json::from(intent_seq)),
                    ("error", Json::from(format!("用户表未更新：{}", e))),
                ]);
                if let Err(audit_error) = error_audit {
                    out.set(
                        "error",
                        Json::from(format!(
                            "用户表未更新：{}；补写 rbac/update-error 也失败：{}",
                            e, audit_error
                        )),
                    );
                }
                return json_response_status(
                    &mut stream,
                    "500 Internal Server Error",
                    &out.to_compact(),
                );
            }
            user_change_reply(
                &mut stream,
                &hub,
                &actor_id,
                payload,
                &next.users,
                UsersSource::File,
                &rbac,
                intent_seq,
            )
        }
        ("DELETE", "/api/admin/users") => {
            // 与 PUT 共用同一把管理写锁：删除也必须是完整事务。
            let _admin_guard = hub_lock(&hub.admin_write);
            let (rbac, users_now, _source) = match effective_state(&hub) {
                Ok(state) => state,
                Err(e) => return admin_unavailable(&mut stream, &e),
            };
            // 锁内二次鉴权：删除同样必须用锁内快照重算权限。
            let actor_perms = match reauthorize_admin_write(
                &hub,
                actor.as_ref(),
                &rbac,
                &users_now,
                AdminCapability::Manage,
            ) {
                Ok(perms) => perms,
                Err(e) => {
                    return json_response_status(&mut stream, "403 Forbidden", &error_body(&e))
                }
            };
            let id = query
                .split('&')
                .find_map(|kv| kv.split_once('='))
                .filter(|(k, _)| *k == "id")
                .map(|(_, v)| pct_decode(v).trim().to_string())
                .unwrap_or_default();
            if !valid_user_id(&id) {
                return json_response_status(
                    &mut stream,
                    "400 Bad Request",
                    &error_body("缺少或非法 id（?id=...）"),
                );
            }
            let Some(existing) = users_now.get(&id).cloned() else {
                return json_response_status(
                    &mut stream,
                    "404 Not Found",
                    &error_body("用户不存在"),
                );
            };
            if existing.role == "owner" && !actor_perms.owner {
                return json_response_status(
                    &mut stream,
                    "403 Forbidden",
                    &error_body("只有 owner 能删除 owner"),
                );
            }
            let mut next = UsersStore {
                source: UsersSource::File,
                users: users_now.clone(),
            };
            next.users.remove(&id);
            let actor_id = actor
                .as_ref()
                .map(|a| a.id.clone())
                .unwrap_or_else(|| "unknown".to_string());
            let payload = Json::obj(vec![
                ("id", Json::from(id.as_str())),
                ("role", Json::from(existing.role.as_str())),
                ("action", Json::from("revoke")),
            ]);
            let intent_seq =
                match audit_rbac(&hub, "rbac/user-update-intent", &actor_id, payload.clone()) {
                    Ok(seq) => seq,
                    Err(e) => {
                        return json_response_status(
                            &mut stream,
                            "500 Internal Server Error",
                            &Json::obj(vec![
                                ("ok", Json::Bool(false)),
                                ("applied", Json::Bool(false)),
                                (
                                    "error",
                                    Json::from(format!(
                                        "用户表未更新：审计 intent 写入失败: {}",
                                        e
                                    )),
                                ),
                            ])
                            .to_compact(),
                        )
                    }
                };
            if let Err(e) = persist_users(&hub, &next) {
                let error_audit =
                    audit_admin_update_error(&hub, &actor_id, "users", intent_seq, &e);
                let mut out = Json::obj(vec![
                    ("ok", Json::Bool(false)),
                    ("applied", Json::Bool(false)),
                    ("intentSeq", Json::from(intent_seq)),
                    ("error", Json::from(format!("用户表未更新：{}", e))),
                ]);
                if let Err(audit_error) = error_audit {
                    out.set(
                        "error",
                        Json::from(format!(
                            "用户表未更新：{}；补写 rbac/update-error 也失败：{}",
                            e, audit_error
                        )),
                    );
                }
                return json_response_status(
                    &mut stream,
                    "500 Internal Server Error",
                    &out.to_compact(),
                );
            }
            user_change_reply(
                &mut stream,
                &hub,
                &actor_id,
                payload,
                &next.users,
                UsersSource::File,
                &rbac,
                intent_seq,
            )
        }
        ("POST", "/api/revert") => {
            if hub_lock(&hub.active).is_some() || !hub_lock(&hub.queue).is_empty() {
                return json_response_status(
                    &mut stream,
                    "409 Conflict",
                    "{\"ok\":false,\"error\":\"任务运行中，先停止再回退\"}",
                );
            }
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            if value.bool_at("confirm") != Some(true) {
                return json_response_status(
                    &mut stream,
                    "400 Bad Request",
                    "{\"ok\":false,\"error\":\"revert 需要 confirm:true\"}",
                );
            }
            let checkpoint = value.str_at("checkpoint").unwrap_or("");
            let path = value.str_at("path").unwrap_or("");
            if checkpoint.is_empty() || path.is_empty() {
                return json_response_status(
                    &mut stream,
                    "400 Bad Request",
                    "{\"ok\":false,\"error\":\"缺少 checkpoint 或 path\"}",
                );
            }
            let revert_actor = actor.as_ref().map(|a| a.id.as_str()).unwrap_or("web");
            let intent_seq = match audit_revert_intent(&hub, checkpoint, path, revert_actor) {
                Ok(seq) => seq,
                Err(e) => {
                    return json_response_status(
                        &mut stream,
                        "500 Internal Server Error",
                        &Json::obj(vec![
                            ("ok", Json::Bool(false)),
                            ("error", Json::from(format!("revert intent 写入失败: {}", e))),
                        ])
                        .to_compact(),
                    );
                }
            };
            match ui_core::checkpoint::revert_file(&hub.workspace, checkpoint, path) {
                Ok(mut out) => {
                    out.set("intentSeq", Json::from(intent_seq));
                    let action = out.str_at("action").unwrap_or("").to_string();
                    match audit_revert(
                        &hub,
                        checkpoint,
                        path,
                        &action,
                        actor.as_ref().map(|a| a.id.as_str()).unwrap_or("web"),
                    ) {
                        Ok(seq) => {
                            out.set("journalSeq", Json::from(seq));
                            hub.push(Json::obj(vec![
                                ("type", Json::from("review")),
                                ("checkpoint", Json::from(checkpoint)),
                                ("path", Json::from(path)),
                                ("action", Json::from(action.as_str())),
                                ("journalSeq", Json::from(seq)),
                            ]));
                            json_response(&mut stream, &out.to_compact())
                        }
                        Err(e) => json_response_status(
                            &mut stream,
                            "500 Internal Server Error",
                            &Json::obj(vec![
                                ("ok", Json::Bool(false)),
                                ("applied", Json::Bool(true)),
                                (
                                    "error",
                                    Json::from(format!(
                                        "{}；文件已回退，但审计失败，需要人工补账",
                                        e
                                    )),
                                ),
                            ])
                            .to_compact(),
                        ),
                    }
                }
                Err(e) => json_response_status(
                    &mut stream,
                    "400 Bad Request",
                    &Json::obj(vec![("ok", Json::Bool(false)), ("error", Json::from(e))])
                        .to_compact(),
                ),
            }
        }
        ("POST", "/api/review") => {
            if hub_lock(&hub.active).is_some() || !hub_lock(&hub.queue).is_empty() {
                return json_response_status(
                    &mut stream,
                    "409 Conflict",
                    "{\"ok\":false,\"error\":\"任务运行中，先停止再 review\"}",
                );
            }
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            if value.bool_at("confirm") != Some(true) {
                return json_response_status(
                    &mut stream,
                    "400 Bad Request",
                    "{\"ok\":false,\"error\":\"review 需要 confirm:true\"}",
                );
            }
            let checkpoint = value.str_at("checkpoint").unwrap_or("");
            if checkpoint.is_empty() {
                return json_response_status(
                    &mut stream,
                    "400 Bad Request",
                    "{\"ok\":false,\"error\":\"缺少 checkpoint\"}",
                );
            }
            let accepted: Vec<String> = value
                .arr_at("accepted")
                .cloned()
                .unwrap_or_default()
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            let actor_id = actor.as_ref().map(|a| a.id.as_str()).unwrap_or("web");
            let intent_seq = match audit_review_intent(&hub, checkpoint, &accepted, actor_id) {
                Ok(seq) => seq,
                Err(e) => {
                    return json_response_status(
                        &mut stream,
                        "500 Internal Server Error",
                        &Json::obj(vec![
                            ("ok", Json::Bool(false)),
                            ("applied", Json::Bool(false)),
                            ("error", Json::from(format!("review 未执行：{}", e))),
                        ])
                        .to_compact(),
                    )
                }
            };
            match ui_core::checkpoint::review(&hub.workspace, checkpoint, &accepted) {
                Ok(mut out) => {
                    match audit_review(&hub, checkpoint, &accepted, &out, actor_id, intent_seq) {
                        Ok(seq) => {
                            out.set("journalSeq", Json::from(seq));
                            out.set("intentSeq", Json::from(intent_seq));
                            hub.push(Json::obj(vec![
                                ("type", Json::from("review")),
                                ("checkpoint", Json::from(checkpoint)),
                                ("written", Json::from(out.u64_at("written").unwrap_or(0))),
                                ("removed", Json::from(out.u64_at("removed").unwrap_or(0))),
                                ("journalSeq", Json::from(seq)),
                                ("intentSeq", Json::from(intent_seq)),
                            ]));
                            json_response(&mut stream, &out.to_compact())
                        }
                        Err(e) => json_response_status(
                            &mut stream,
                            "500 Internal Server Error",
                            &Json::obj(vec![
                                ("ok", Json::Bool(false)),
                                ("applied", Json::Bool(true)),
                                ("intentSeq", Json::from(intent_seq)),
                                (
                                    "error",
                                    Json::from(format!(
                                    "{}；文件已写回，但结论审计失败，intent 已落账，需要人工补账",
                                    e
                                )),
                                ),
                            ])
                            .to_compact(),
                        ),
                    }
                }
                Err(e) => {
                    let _ = audit_review_error(&hub, checkpoint, &e, actor_id, intent_seq);
                    json_response_status(
                        &mut stream,
                        "400 Bad Request",
                        &Json::obj(vec![
                            ("ok", Json::Bool(false)),
                            ("intentSeq", Json::from(intent_seq)),
                            ("error", Json::from(e)),
                        ])
                        .to_compact(),
                    )
                }
            }
        }
        ("GET", "/api/metrics") => text_response(&mut stream, &metrics_text(&hub)),
        ("GET", "/api/runview") => json_response(&mut stream, &run_view(&hub).to_compact()),
        ("GET", "/api/verify") => {
            let session = hub_lock(&hub.session).clone();
            let path = session_file(&hub.workspace, &session);
            let report = match ui_core::stream_verify::verify_stream(&path) {
                Ok(r) => r,
                Err(e) => {
                    return json_response_status(
                        &mut stream,
                        "500 Internal Server Error",
                        &Json::obj(vec![
                            ("ok", Json::Bool(false)),
                            ("error", Json::from(e.to_string())),
                        ])
                        .to_compact(),
                    )
                }
            };
            let corrupt = match &report.corrupt {
                Some(c) => Json::obj(vec![
                    ("seq", c.seq.map(Json::from).unwrap_or(Json::Null)),
                    ("reason", Json::from(c.reason.as_str())),
                    ("torn", Json::Bool(c.torn)),
                ]),
                None => Json::Null,
            };
            let out = Json::obj(vec![
                (
                    "ok",
                    Json::Bool(
                        report.corrupt.as_ref().map(|c| c.torn).unwrap_or(true)
                            && report.open_turn.is_none()
                            && report.open_tools.is_empty(),
                    ),
                ),
                ("events", Json::from(report.events)),
                ("turns", Json::from(report.turns)),
                ("toolStarts", Json::from(report.tool_starts)),
                ("firstSeq", Json::from(report.first_seq)),
                ("lastSeq", Json::from(report.last_seq)),
                ("openTurn", report.open_turn.map(Json::from).unwrap_or(Json::Null)),
                (
                    "openTools",
                    Json::Arr(report.open_tools.iter().map(|s| Json::from(s.as_str())).collect()),
                ),
                ("corrupt", corrupt),
                ("path", Json::from(path.to_string_lossy().as_ref())),
            ]);
            json_response(&mut stream, &out.to_compact())
        }
        ("GET", "/api/state") => {
            // 页面刷新后要靠这三样把按钮恢复成真相：在跑哪个、排队有哪些、
            // 哪一张审批卡还等着人点。
            let (active, queued) = hub.task_view();
            let pending = hub.approval_view();
            let latest_checkpoint = ui_core::checkpoint::list(&hub.workspace)
                .ok()
                .and_then(|rows| rows.first().cloned());
            let state = vec![
                ("busy", Json::Bool(hub.busy.load(Ordering::SeqCst))),
                ("seq", Json::from(hub.seq.load(Ordering::SeqCst))),
                ("minSeq", Json::from(hub.min_seq())),
                ("epoch", Json::from(hub.epoch)),
                (
                    "taskId",
                    match active {
                        Some(id) => Json::from(id),
                        None => Json::Null,
                    },
                ),
                (
                    "queued",
                    Json::Arr(queued.iter().map(|id| Json::from(id.as_str())).collect()),
                ),
                (
                    "approvalId",
                    match pending.as_ref().map(|p| p.0.clone()) {
                        Some(id) => Json::from(id),
                        None => Json::Null,
                    },
                ),
                (
                    "approvalCallId",
                    match pending.as_ref().map(|p| p.1.clone()) {
                        Some(id) => Json::from(id),
                        None => Json::Null,
                    },
                ),
                (
                    "checkpoint",
                    latest_checkpoint
                        .as_ref()
                        .and_then(|c| c.str_at("id"))
                        .map(Json::from)
                        .unwrap_or(Json::Null),
                ),
                (
                    "checkpointLabel",
                    latest_checkpoint
                        .as_ref()
                        .and_then(|c| c.str_at("label"))
                        .map(Json::from)
                        .unwrap_or(Json::Null),
                ),
                (
                    "actor",
                    actor
                        .as_ref()
                        .map(|a| Json::from(a.id.as_str()))
                        .unwrap_or(Json::Null),
                ),
                (
                    "roles",
                    Json::Arr(
                        actor
                            .as_ref()
                            .map(|a| a.roles.iter().map(|r| Json::from(r.as_str())).collect())
                            .unwrap_or_default(),
                    ),
                ),
                // 管理面表单据此决定按钮是否可用：不让页面自己根据角色名猜权限，
                // 否则矩阵改了之后页面还按旧规则亮着按钮，点下去才 403。
                (
                    "perms",
                    actor
                        .as_ref()
                        .and_then(|a| match &*hub_lock(&hub.rbac) {
                            RbacConfig::Valid(rbac) => Some(a.perms(rbac)),
                            RbacConfig::Invalid(_) => None,
                        })
                        .map(|p| {
                            Json::obj(vec![
                                ("write", Json::Bool(p.write)),
                                ("audit", Json::Bool(p.audit)),
                                ("manage", Json::Bool(p.manage)),
                                ("owner", Json::Bool(p.owner)),
                            ])
                        })
                        .unwrap_or(Json::Null),
                ),
            ];
            json_response(&mut stream, &Json::obj(state).to_compact())
        }
        ("POST", "/api/mode") => {
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            match value.str_at("mode").and_then(ui_core::Mode::parse) {
                Some(m) => {
                    *hub.mode.lock().unwrap() = m;
                    hub.push(Json::obj(vec![
                        ("type", Json::from("mode")),
                        ("mode", Json::from(m.name())),
                    ]));
                    json_response(&mut stream, "{\"ok\":true}")
                }
                None => json_response(&mut stream, "{\"ok\":false,\"reason\":\"bad mode\"}"),
            }
        }
        ("POST", "/api/runconfig") => {
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            let has_max = value.get("maxSteps").is_some();
            let has_tools = value.get("tools").is_some();
            let has_provider = value.get("provider").is_some();
            let has_require_write = value.get("requireWrite").is_some();
            if !has_max && !has_tools && !has_provider && !has_require_write {
                return json_response_status(
                    &mut stream,
                    "400 Bad Request",
                    "{\"ok\":false,\"error\":\"expected maxSteps, tools, provider and/or requireWrite\"}",
                );
            }
            if has_max {
                let n = value.u64_at("maxSteps").unwrap_or(0);
                if n > 100 {
                    return json_response_status(
                        &mut stream,
                        "400 Bad Request",
                        "{\"ok\":false,\"error\":\"maxSteps must be 1..100\"}",
                    );
                }
                *hub.run_max_steps.lock().unwrap() = if n == 0 { None } else { Some(n as usize) };
            }
            if has_tools {
                if matches!(value.get("tools"), Some(Json::Null)) {
                    *hub.run_tools.lock().unwrap() = None;
                } else {
                    let names: Vec<String> = value
                        .arr_at("tools")
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(|v| v.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    *hub.run_tools.lock().unwrap() = Some(names);
                }
            }
            if has_provider {
                if matches!(value.get("provider"), Some(Json::Null)) {
                    *hub.run_provider.lock().unwrap() = None;
                } else {
                    let name = value.str_at("provider").unwrap_or("");
                    if name.is_empty() {
                        return json_response_status(
                            &mut stream,
                            "400 Bad Request",
                            "{\"ok\":false,\"error\":\"provider must be a name or null\"}",
                        );
                    }
                    let path = providers::default_path(&hub.workspace);
                    let reg = match providers::Registry::load(&path) {
                        Ok(reg) => reg,
                        Err(e) => {
                            return json_response_status(
                                &mut stream,
                                "400 Bad Request",
                                &Json::obj(vec![
                                    ("ok", Json::Bool(false)),
                                    ("error", Json::from(e)),
                                ])
                                .to_compact(),
                            )
                        }
                    };
                    if reg.pick(Some(name)).is_none() {
                        return json_response_status(
                            &mut stream,
                            "400 Bad Request",
                            &Json::obj(vec![
                                ("ok", Json::Bool(false)),
                                ("error", Json::from(format!("unknown provider: {}", name))),
                            ])
                            .to_compact(),
                        );
                    }
                    *hub.run_provider.lock().unwrap() = Some(name.to_string());
                }
            }
            if has_require_write {
                match value.get("requireWrite") {
                    Some(Json::Null) => *hub.run_require_write.lock().unwrap() = None,
                    Some(Json::Bool(v)) => *hub.run_require_write.lock().unwrap() = Some(*v),
                    _ => {
                        return json_response_status(
                            &mut stream,
                            "400 Bad Request",
                            "{\"ok\":false,\"error\":\"requireWrite must be boolean or null\"}",
                        )
                    }
                }
            }
            let max = *hub.run_max_steps.lock().unwrap();
            let tools = hub.run_tools.lock().unwrap().clone();
            let provider = hub.run_provider.lock().unwrap().clone();
            let require_write = *hub.run_require_write.lock().unwrap();
            json_response(
                &mut stream,
                &Json::obj(vec![
                    ("ok", Json::Bool(true)),
                    (
                        "provider",
                        provider
                            .map(|p| Json::from(p))
                            .unwrap_or(Json::Null),
                    ),
                    (
                        "maxSteps",
                        max.map(Json::from).unwrap_or(Json::Null),
                    ),
                    (
                        "requireWrite",
                        require_write.map(Json::Bool).unwrap_or(Json::Null),
                    ),
                    (
                        "tools",
                        match tools {
                            Some(names) => Json::Arr(
                                names.iter().map(|n| Json::from(n.as_str())).collect(),
                            ),
                            None => Json::Null,
                        },
                    ),
                ])
                .to_compact(),
            )
        }
        ("POST", "/api/cancel") => {
            // 两种取消要分得开：停正在跑的那一轮，还是撤掉还在排队的那条消息。
            // 不带 taskId = 老语义（停当前的），带 = 只动点名那个。
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            let target = value
                .str_at("taskId")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| {
                    query
                        .split('&')
                        .find_map(|kv| kv.split_once('='))
                        .filter(|(k, _)| *k == "task")
                        .map(|(_, v)| pct_decode(v))
                });
            let (ok, outcome) = match hub.cancel_task(target.as_deref()) {
                Cancelled::Active(id) => {
                    hub.push(Json::obj(vec![
                        ("type", Json::from("cancel-requested")),
                        ("taskId", Json::from(id.as_str())),
                        ("stage", Json::from("running")),
                    ]));
                    (true, format!("running:{}", id))
                }
                Cancelled::Queued(ids) => {
                    hub.push(Json::obj(vec![
                        ("type", Json::from("task-cancelled")),
                        (
                            "taskIds",
                            Json::Arr(ids.iter().map(|i| Json::from(i.as_str())).collect()),
                        ),
                        ("stage", Json::from("queued")),
                    ]));
                    // 叫醒 worker 去补那笔「没跑」的账：不叫的话，最后一条被撤的消息
                    // 可能永远等不到下一次唤醒，日志里就只剩「没做」。
                    let _ = task_tx.send(Hub::wake_signal());
                    (true, format!("queued:{}", ids.join(",")))
                }
                Cancelled::Idle => (false, "idle".to_string()),
            };
            json_response(
                &mut stream,
                &Json::obj(vec![
                    ("ok", Json::Bool(ok)),
                    ("outcome", Json::from(outcome.as_str())),
                    (
                        "reason",
                        Json::from(if ok {
                            ""
                        } else {
                            "现在没有正在跑或排队的任务"
                        }),
                    ),
                ])
                .to_compact(),
            )
        }
        ("GET", path_) if path_.starts_with("/api/tool/") => {
            let id = path_.trim_start_matches("/api/tool/").parse::<u64>();
            match id.ok().and_then(|i| hub.tool(i)) {
                Some(tool) => json_response(&mut stream, &tool.to_compact()),
                None => {
                    let _ =
                        stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                    Ok(())
                }
            }
        }
        ("POST", "/api/say") => {
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            let text = value.str_at("text").unwrap_or("").trim().to_string();
            if text.is_empty() {
                return json_response(&mut stream, "{\"ok\":false}");
            }
            let task = hub.new_task(text.clone());
            let task_id = task.id.clone();
            // user 事件不在 HTTP 线程发：如果这次入队前有会话切换，worker 会先
            // 发 session-switched，前端会清空 DOM；这里先发 user 就会被清掉。
            // 由 worker 在切换完成后再发，保证“先切会话，再显示这条消息”。
            // 先入队再发信号：worker 只看队列，反序会让一条消息永远没人捡。
            let position = hub.enqueue(&task);
            let _ = task_tx.send(task);
            json_response(
                &mut stream,
                &Json::obj(vec![
                    ("ok", Json::Bool(true)),
                    ("taskId", Json::from(task_id.as_str())),
                    ("queued", Json::from(position)),
                ])
                .to_compact(),
            )
        }
        ("POST", "/api/approve") => {
            let value = json::parse(body.trim()).unwrap_or(Json::Null);
            // 空串与不认识的词都落到拒绝（安全默认），但回执里要说出来：
            // 静默把 `yes-pls` 变成拒绝，和静默把拒绝变成批准一样不可解释。
            let verdict = value.str_at("verdict").unwrap_or("");
            let approval_id = value.str_at("approvalId").unwrap_or("");
            let call_id = value.str_at("callId").unwrap_or("");
            let mut response = ApprovalResponse::parse_verdict(verdict);
            if let Some(a) = actor.as_ref() {
                response = response.by(&a.id);
            }
            // 身份必须点名对上：旧实现谁答都算，于是「双击批准」= 批准两次，
            // 开着的老页面还能把答案投给下一张根本不同的审批卡。
            let reply = match hub.answer(approval_id, call_id, response.clone()) {
                Answer::Accepted {
                    approval_id,
                    call_id,
                } => {
                    let mut reply = Json::obj(vec![
                        ("ok", Json::Bool(true)),
                        ("approvalId", Json::from(approval_id.as_str())),
                        ("callId", Json::from(call_id.as_str())),
                        ("verdict", Json::from(response.decision.name())),
                        ("scope", Json::from(response.scope.name())),
                    ]);
                    if let Some(note) = verdict_note(verdict) {
                        reply.set("note", Json::from(note));
                    }
                    reply
                }
                Answer::Stale {
                    expected_approval_id,
                    expected_call_id,
                } => {
                    let mut reply = Json::obj(vec![
                        ("ok", Json::Bool(false)),
                        ("reason", Json::from("stale")),
                        (
                            "expectedApprovalId",
                            Json::from(expected_approval_id.as_str()),
                        ),
                        ("expectedCallId", Json::from(expected_call_id.as_str())),
                    ]);
                    // 认错人之外还可能认错词：两种失败都得当场说清，
                    // 否则页面只会显示"没批下来"，人去猜是哪一边的问题。
                    reply.set("verdict", Json::from(response.decision.name()));
                    if let Some(note) = verdict_note(verdict) {
                        reply.set("note", Json::from(note));
                    }
                    reply
                }
                Answer::Gone => Json::obj(vec![
                    ("ok", Json::Bool(false)),
                    ("reason", Json::from("no-pending-approval")),
                ]),
            };
            json_response(&mut stream, &reply.to_compact())
        }
        ("GET", "/api/events") => sse(&mut stream, hub, query),
        _ => {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
            Ok(())
        }
    }
}

/// 没有 token：不给页面、不给数据，也不泄露任何工作区信息。
/// 浏览器跨源写请求防护。
///
/// 没有 Origin / Sec-Fetch-Site 的请求（curl、本地脚本）保持兼容；浏览器发起
/// 的 fetch/表单一定会带其中一个，跨源值会被拒绝。
fn same_origin_request(headers: &std::collections::HashMap<String, String>) -> bool {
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
fn disabled_account(stream: &mut TcpStream, api: bool) -> std::io::Result<()> {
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

fn unauthorized(stream: &mut TcpStream, api: bool) -> std::io::Result<()> {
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
fn make_token() -> Result<String, String> {
    make_token_with(fill_random)
}

fn make_token_with(
    mut fill: impl FnMut(&mut [u8]) -> Result<(), String>,
) -> Result<String, String> {
    let mut bytes = [0u8; 16];
    fill(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{:02x}", b)).collect())
}

#[cfg(unix)]
fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    fill_random_from(std::path::Path::new("/dev/urandom"), buf)
}

#[cfg(unix)]
fn fill_random_from(path: &std::path::Path, buf: &mut [u8]) -> Result<(), String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("打开随机源失败: {}", e))?;
    f.read_exact(buf)
        .map_err(|e| format!("读取随机源失败: {}", e))
}

#[cfg(windows)]
fn fill_random(buf: &mut [u8]) -> Result<(), String> {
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
fn fill_random(_buf: &mut [u8]) -> Result<(), String> {
    Err("当前平台没有可用的系统随机源".to_string())
}

/// 会话名 → 日志文件。default 保持老路径（历史日志继续可读）。
fn valid_session(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && ui_core::secrets::find(name).is_empty()
}

fn open_project_url(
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
            "--workspace" | "--port" | "--session" | "--journal" | "--providers" | "--project-root"
        ) {
            let _ = args.next();
            continue;
        }
        if s.starts_with("--workspace=")
            || s.starts_with("--port=")
            || s.starts_with("--session=")
            || s.starts_with("--journal=")
            || s.starts_with("--providers=")
            || s.starts_with("--project-root=")
        {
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

fn provider_model(
    ws: &std::path::Path,
    name: &str,
) -> Result<Box<dyn ui_core::model::Model + Send>, String> {
    let path = providers::default_path(ws);
    let reg = providers::Registry::load(&path)?;
    let p = reg
        .pick(Some(name))
        .ok_or_else(|| format!("没有名为 `{}` 的 provider", name))?;
    providers::model_for(p)
}

fn session_file(ws: &std::path::Path, name: &str) -> std::path::PathBuf {
    if name == "default" {
        ws.join(".ui").join("journal.jsonl")
    } else {
        ws.join(".ui")
            .join("sessions")
            .join(format!("{}.jsonl", name))
    }
}

/// 补记一条从未开始的任务。切会话与写账任何一个失败都必须向上返回；
/// worker 收到错误后停止，绝不能吞掉错误继续执行后面的任务。
fn append_skipped_audit(
    agent: &mut Agent,
    hub: &Hub,
    id: &str,
    text: &str,
    task_session: &str,
    reason: &str,
) -> Result<(), String> {
    let task_session = if task_session.is_empty() {
        hub_lock(&hub.session).clone()
    } else {
        task_session.to_string()
    };
    let task_session = if task_session.is_empty() {
        "default".to_string()
    } else {
        task_session
    };
    if !valid_session(&task_session) {
        return Err("拒绝补记到非法或疑似凭据的会话名".to_string());
    }
    let path = session_file(&hub.workspace, &task_session);
    if agent.journal_path() != path.as_path() {
        agent
            .switch_journal(&path)
            .map_err(|e| format!("补记排队取消失败，拒绝写入其他会话: {}", e))?;
    }
    agent
        .log_event(
            "turn/skipped",
            Json::obj(vec![
                ("task", Json::from(id)),
                ("session", Json::from(task_session.as_str())),
                ("reason", Json::from(reason)),
                ("text", Json::from(text)),
            ]),
        )
        .map_err(|e| format!("补记排队取消写账失败，停止 worker: {}", e))
}

fn journal_state_key(path: &std::path::Path) -> std::path::PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Journal 每条记录都带安全的最小威胁状态。Hub 重启或首次切换到某个会话时，
/// 必须恢复它，再静态重放已经落账的历史；否则模型尾部会从空 Hub 流漏出去。
fn restore_hub_snapshot_from_journal(
    path: &std::path::Path,
) -> Option<(ui_core::secrets::StreamRedactor, u64, String)> {
    let (events, corrupt) = ui_core::Journal::read(path).ok()?;
    if corrupt.is_some() {
        return None;
    }
    let mut stream = ui_core::secrets::StreamRedactor::default();
    let identity = if let Some(last) = events.last() {
        stream
            .restore_durable_state(last.str_at("redactionState")?)
            .ok()?;
        (
            last.u64_at("seq").unwrap_or(0),
            last.str_at("hash")?.to_string(),
        )
    } else {
        (0, ui_core::journal::GENESIS.to_string())
    };
    Some((stream, identity.0, identity.1))
}

#[cfg(test)]
fn restore_hub_stream_from_journal(
    path: &std::path::Path,
) -> Option<ui_core::secrets::StreamRedactor> {
    restore_hub_snapshot_from_journal(path).map(|(stream, _, _)| stream)
}

/// 以 Agent 的实际 journal 和 Hub 当前会话共同决定是否切换。补记排队取消时
/// Agent 可能已切到别的会话，只有 Hub 名称相等不足以证明落账目标正确。
fn restore_target_hub_stream(
    hub: &Hub,
    path: &std::path::Path,
    target: &ui_core::Journal,
) -> Result<ui_core::secrets::StreamRedactor, AgentError> {
    let target_key = journal_state_key(path);
    let target_identity = target.stream_identity();
    hub_lock(&hub.redaction_streams)
        .get(&target_key)
        .filter(|(_, seq, prev)| *seq == target_identity.0 && *prev == target_identity.1)
        .map(|(stream, _, _)| stream.clone())
        .or_else(|| {
            restore_hub_snapshot_from_journal(path)
                .filter(|(_, seq, prev)| *seq == target_identity.0 && *prev == target_identity.1)
                .map(|(stream, _, _)| stream)
        })
        .ok_or_else(|| {
            AgentError::Journal(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "恢复目标会话的脱敏流状态失败（fail closed）",
            ))
        })
}

/// 以 Agent 的实际 journal 和 Hub 当前会话共同决定是否切换。补记排队取消时
/// Agent 可能已切到别的日志，只有 Hub 名称相等不足以证明落账目标正确。
fn switch_agent_to_task_session(
    agent: &mut Agent,
    hub: &Hub,
    task_session: &str,
) -> Result<bool, String> {
    switch_agent_to_task_session_with(agent, hub, task_session, |path, target| {
        restore_target_hub_stream(hub, path, target)
    })
}

fn switch_agent_to_task_session_with(
    agent: &mut Agent,
    hub: &Hub,
    task_session: &str,
    restore: impl FnOnce(
        &std::path::Path,
        &ui_core::Journal,
    ) -> Result<ui_core::secrets::StreamRedactor, AgentError>,
) -> Result<bool, String> {
    if task_session.is_empty() {
        return Ok(false);
    }
    if !valid_session(task_session) {
        return Err("拒绝切换到非法或疑似凭据的会话名".to_string());
    }
    let path = session_file(&hub.workspace, task_session);
    // 从读取当前会话到重放完目标历史，整段切换都与 Hub 发布串行。
    // 否则并发 push 可能在旧状态克隆后更新真实流，随后被切换写回的旧快照覆盖。
    let _serial = hub_lock(&hub.redaction_lock);
    let current_session = hub_lock(&hub.session).clone();
    if agent.journal_path() == path.as_path() && current_session == task_session {
        return Ok(false);
    }

    // Agent 可能因排队取消补记而单独切到别的日志；此时它的 identity 不属于
    // Hub 当前会话。无法证明对应关系时就放弃内存快照，回到目标日志的持久状态，
    // 绝不能把旧 Hub 流绑到一个无关 Journal 位置上。
    let current_path = hub_lock(&hub.redaction_path).clone();
    let current_identity = current_path.as_ref().and_then(|current| {
        (agent.journal_path() == current.as_path()).then(|| agent.journal.stream_identity())
    });
    let mut prepared: Option<(ui_core::secrets::StreamRedactor, std::path::PathBuf)> = None;

    // 两阶段切换：Agent 先验证并打开目标日志，再调用这里的闭包准备 Hub 状态。
    // 恢复失败时 Agent 尚未提交切换，Hub/session/log 也全部保持原样。
    agent
        .switch_journal_with(&path, |target| {
            let target_key = journal_state_key(&path);
            let restored = restore(&path, target)?;

            if let (Some(current), Some((seq, prev))) =
                (current_path.as_ref(), current_identity.as_ref())
            {
                let state = hub_lock(&hub.redaction_stream).clone();
                hub_lock(&hub.redaction_streams)
                    .insert(current.clone(), (state, *seq, prev.clone()));
            }
            prepared = Some((restored, target_key));
            Ok::<(), AgentError>(())
        })
        .map_err(|e| format!("切换会话失败: {}", e))?;

    let (restored, target_key) = prepared.expect("目标状态准备成功后才能提交切换");
    *hub_lock(&hub.session) = task_session.to_string();
    // 只清掉与本次任务相同的 pending，避免把更晚的切换吞掉。
    let mut pending = hub_lock(&hub.pending_session);
    if pending.as_deref() == Some(task_session) {
        *pending = None;
    }
    drop(pending);
    *hub_lock(&hub.redaction_stream) = restored;
    *hub_lock(&hub.redaction_path) = Some(target_key);
    hub.clear_log();
    hub.push_locked(Json::obj(vec![
        ("type", Json::from("session-switched")),
        ("session", Json::from(task_session)),
    ]));
    // 同进程快照与跨进程持久状态都已恢复；历史只能静态展示。
    replay_journal_into_hub_locked(hub, &path, true);
    Ok(true)
}

/// 列出会话：名字、事件数、最后活动时间
fn audit_review_intent(
    hub: &Hub,
    checkpoint: &str,
    accepted: &[String],
    actor: &str,
) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&path).map_err(|e| format!("写审计 intent 失败: {}", e))?;
    let event = journal
        .append(
            "review/intent",
            Json::obj(vec![
                ("actor", Json::from(actor)),
                ("checkpoint", Json::from(checkpoint)),
                (
                    "accepted",
                    Json::Arr(accepted.iter().map(|a| Json::from(a.as_str())).collect()),
                ),
            ]),
        )
        .map_err(|e| format!("写审计 intent 失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

fn audit_review_error(
    hub: &Hub,
    checkpoint: &str,
    error: &str,
    actor: &str,
    intent_seq: u64,
) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&path).map_err(|e| format!("写审计 error 失败: {}", e))?;
    let event = journal
        .append(
            "review/error",
            Json::obj(vec![
                ("actor", Json::from(actor)),
                ("checkpoint", Json::from(checkpoint)),
                ("error", Json::from(error)),
                ("intentSeq", Json::from(intent_seq)),
            ]),
        )
        .map_err(|e| format!("写审计 error 失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

fn audit_review(
    hub: &Hub,
    checkpoint: &str,
    accepted: &[String],
    out: &Json,
    actor: &str,
    intent_seq: u64,
) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&path).map_err(|e| format!("写审计日志失败: {}", e))?;
    let payload = Json::obj(vec![
        ("actor", Json::from(actor)),
        ("checkpoint", Json::from(checkpoint)),
        (
            "accepted",
            Json::Arr(accepted.iter().map(|a| Json::from(a.as_str())).collect()),
        ),
        ("written", Json::from(out.u64_at("written").unwrap_or(0))),
        ("removed", Json::from(out.u64_at("removed").unwrap_or(0))),
        ("backup", out.get("backup").cloned().unwrap_or(Json::Null)),
        ("intentSeq", Json::from(intent_seq)),
    ]);
    let event = journal
        .append("review/apply", payload)
        .map_err(|e| format!("写审计日志失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

fn review_history(hub: &Hub) -> Json {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let path = session_file(&hub.workspace, &session);
    let Ok((events, _)) = ui_core::Journal::read(&path) else {
        return Json::Arr(Vec::new());
    };
    let mut rows: Vec<Json> = events
        .into_iter()
        .filter(|e| {
            matches!(
                e.str_at("kind"),
                Some("review/apply") | Some("review/revert")
            )
        })
        .map(|e| {
            Json::obj(vec![
                ("kind", Json::from(e.str_at("kind").unwrap_or(""))),
                ("ts", Json::from(e.u64_at("ts").unwrap_or(0))),
                (
                    "checkpoint",
                    Json::from(e.str_at("checkpoint").unwrap_or("")),
                ),
                ("path", Json::from(e.str_at("path").unwrap_or(""))),
                ("actor", Json::from(e.str_at("actor").unwrap_or(""))),
                ("written", Json::from(e.u64_at("written").unwrap_or(0))),
                ("removed", Json::from(e.u64_at("removed").unwrap_or(0))),
                ("action", Json::from(e.str_at("action").unwrap_or(""))),
            ])
        })
        .collect();
    rows.reverse();
    Json::Arr(rows)
}

fn audit_revert_intent(
    hub: &Hub,
    checkpoint: &str,
    path: &str,
    actor: &str,
) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() { "default".to_string() } else { s }
    };
    let journal_path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&journal_path).map_err(|e| format!("写审计日志失败: {}", e))?;
    let event = journal
        .append(
            "review/revert-intent",
            Json::obj(vec![
                ("actor", Json::from(actor)),
                ("checkpoint", Json::from(checkpoint)),
                ("path", Json::from(path)),
            ]),
        )
        .map_err(|e| format!("写审计日志失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

fn audit_revert(
    hub: &Hub,
    checkpoint: &str,
    path: &str,
    action: &str,
    actor: &str,
) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let journal_path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&journal_path).map_err(|e| format!("写审计日志失败: {}", e))?;
    let event = journal
        .append(
            "review/revert",
            Json::obj(vec![
                ("actor", Json::from(actor)),
                ("checkpoint", Json::from(checkpoint)),
                ("path", Json::from(path)),
                ("action", Json::from(action)),
            ]),
        )
        .map_err(|e| format!("写审计日志失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

fn audit_export(hub: &Hub, since: Option<u64>, limit: Option<usize>) -> Result<Json, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let path = session_file(&hub.workspace, &session);
    let (mut events, corrupt) =
        ui_core::Journal::read(&path).map_err(|e| format!("读审计日志失败: {}", e))?;
    if corrupt.is_some() {
        return Err("审计日志损坏，拒绝导出".to_string());
    }
    let total = events.len() as u64;
    if let Some(since) = since {
        events.retain(|e| e.u64_at("seq").unwrap_or(0) >= since);
    }
    let cap = limit.map(|n| n.clamp(1, 10_000));
    if let Some(cap) = cap {
        events.truncate(cap);
    }
    let canonical = events
        .iter()
        .map(|e| e.to_compact())
        .collect::<Vec<_>>()
        .join("\n");
    let digest = ui_core::sha256::hex(canonical.as_bytes());
    let since_value = since.unwrap_or(0);
    let limit_value = cap.unwrap_or(0);
    let key_id = hub.audit_key_id.as_deref().unwrap_or("");
    let signed = format!(
        "ui-audit-v1\nsession={}\ntotal={}\ncount={}\nsince={}\nlimit={}\nkeyId={}\nsha256={}\n{}",
        session,
        total,
        events.len(),
        since_value,
        limit_value,
        key_id,
        digest,
        canonical
    );
    let hmac = hub.audit_hmac_key.as_deref().map(|key| {
        let bytes = ui_core::sha256::hmac_sha256(key.as_bytes(), signed.as_bytes());
        bytes
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<String>()
    });
    Ok(Json::obj(vec![
        ("version", Json::from(1u64)),
        ("session", Json::from(session.as_str())),
        ("exportedAt", Json::from(ui_core::time::now_ms())),
        ("total", Json::from(total)),
        ("count", Json::from(events.len() as u64)),
        ("since", Json::from(since_value)),
        ("limit", Json::from(limit_value)),
        ("events", Json::Arr(events)),
        ("sha256", Json::from(digest.as_str())),
        ("hmacAlg", Json::from("HMAC-SHA256")),
        ("keyId", Json::from(key_id)),
        ("hmac", hmac.map(Json::from).unwrap_or(Json::Null)),
    ]))
}

/// 一次请求里"矩阵 + 生效用户表 + 用户表来源"的快照。
///
/// 三样必须一起取：先矩阵后用户表（全局锁顺序），否则同一响应里可能出现
/// "新角色被删、旧用户还指向它"这种前后不一致的视图。
fn effective_state(
    hub: &Hub,
) -> Result<
    (
        Rbac,
        std::collections::BTreeMap<String, UserRecord>,
        UsersSource,
    ),
    String,
> {
    let rbac_cfg = hub_lock(&hub.rbac);
    let users_cfg = hub_lock(&hub.users);
    let rbac = match &*rbac_cfg {
        RbacConfig::Valid(rbac) => rbac.clone(),
        RbacConfig::Invalid(e) => return Err(format!("RBAC 配置不可用：{}", e)),
    };
    let store = match &*users_cfg {
        UsersConfig::Valid(store) => store.clone(),
        UsersConfig::Invalid(e) => return Err(format!("用户存储不可用：{}", e)),
    };
    let users = effective_users(&store, &rbac);
    Ok((rbac, users, store.source))
}

/// 拿到 `admin_write` 锁之后的二次鉴权。
///
/// 入口预检发生在锁外：从预检通过到真正落盘之间有一个窗口，另一个管理员
/// 可能已经通过角色矩阵或用户映射把 actor 降权。只信入口快照的话，降权后的
/// 第一个写请求仍会带着旧权限生效（TOCTOU）。这里用**即将被改写的那份状态**
/// 重新算一遍：
///
/// - 用户映射（`users.json`，或回退的 `rbac.json#users`）优先于头里的角色，
///   与请求入口的 `apply_user_mapping` 一致；
/// - 映射里 `disabled: true` 的账号同样拒绝；
/// - 角色矩阵里找不到角色 = 该角色没有权限（fail closed）。
///
/// 非受信代理模式没有 actor / RBAC 判定（本地单用户），保持原行为。
/// 返回的 `Perms` 是**重算后**的快照，调用方后续的 owner 判定也必须用它，
/// 不能再用入口时的那一份。
fn reauthorize_admin_write(
    hub: &Hub,
    actor: Option<&Actor>,
    rbac: &Rbac,
    users: &std::collections::BTreeMap<String, UserRecord>,
    need: AdminCapability,
) -> Result<Perms, String> {
    if hub.trusted_proxy.is_none() {
        return Ok(actor.map(|a| a.perms(rbac)).unwrap_or_default());
    }
    let Some(actor) = actor else {
        return Err("管理面写操作需要受信代理身份（actor 缺失）".to_string());
    };
    let mut current = actor.clone();
    if let Some(record) = users.get(&actor.id) {
        if record.disabled {
            return Err("账号已禁用（.ui/users.json disabled=true），拒绝写操作".to_string());
        }
        current.roles = vec![record.role.clone()];
    }
    let perms = current.perms(rbac);
    let allowed = match need {
        AdminCapability::Manage => perms.manage,
        AdminCapability::Owner => perms.owner,
    };
    if !allowed {
        let required = match need {
            AdminCapability::Manage => "manage",
            AdminCapability::Owner => "owner",
        };
        return Err(format!(
            "当前账号已不具备 {}（可能在等待管理写锁期间被撤销/降权），拒绝写操作",
            required
        ));
    }
    Ok(perms)
}

/// GET /api/admin/rbac 的输出。`source` 明确告诉人这份矩阵是从哪来的；
/// `users` 是当前**生效**的映射，`usersSource` 说明它来自 users.json 还是旧格式。
fn rbac_payload(
    rbac: &Rbac,
    users: &std::collections::BTreeMap<String, UserRecord>,
    users_source: UsersSource,
) -> Json {
    let mut out = rbac.to_json();
    out.set(
        "users",
        Json::Obj(
            users
                .iter()
                .map(|(id, user)| (id.clone(), Json::from(user.role.as_str())))
                .collect(),
        ),
    );
    out.set("source", Json::from(".ui/rbac.json"));
    out.set("usersSource", Json::from(users_source.label()));
    out
}

/// GET /api/admin/users 的输出。`roles` 一并返回：页面的角色下拉框直接用它，
/// 少一次请求，也不会把刚删掉的角色留在选项里。
fn users_payload(
    users: &std::collections::BTreeMap<String, UserRecord>,
    source: UsersSource,
    rbac: &Rbac,
) -> Json {
    Json::obj(vec![
        ("ok", Json::Bool(true)),
        ("source", Json::from(source.label())),
        (
            "users",
            Json::Arr(users.values().map(user_record_json).collect()),
        ),
        (
            "roles",
            Json::Arr(rbac.roles.keys().map(|r| Json::from(r.as_str())).collect()),
        ),
    ])
}

fn user_record_json(user: &UserRecord) -> Json {
    let mut item = Json::obj(vec![
        ("id", Json::from(user.id.as_str())),
        ("role", Json::from(user.role.as_str())),
        ("disabled", Json::Bool(user.disabled)),
    ]);
    if let Some(display) = &user.display {
        item.set("display", Json::from(display.as_str()));
    }
    item
}

fn admin_unavailable(stream: &mut TcpStream, error: &str) -> std::io::Result<()> {
    json_response_status(
        stream,
        "503 Service Unavailable",
        &Json::obj(vec![
            ("ok", Json::Bool(false)),
            ("error", Json::from(format!("管理面配置不可用：{}", error))),
        ])
        .to_compact(),
    )
}

fn error_body(message: &str) -> String {
    Json::obj(vec![
        ("ok", Json::Bool(false)),
        ("error", Json::from(message)),
    ])
    .to_compact()
}

/// 先原子落盘，再换内存态：盘上失败时内存保持旧矩阵，避免"响应说成功、重启就回退"。
fn persist_rbac(hub: &Hub, next: &Rbac) -> Result<(), String> {
    save_rbac(&hub.workspace, next)?;
    *hub_lock(&hub.rbac) = RbacConfig::Valid(next.clone());
    Ok(())
}

/// 写当前 session 的 journal。kind 固定为 `rbac/role-update` / `rbac/user-update`。
fn audit_rbac(hub: &Hub, kind: &str, actor: &str, payload: Json) -> Result<u64, String> {
    let session = {
        let s = hub_lock(&hub.session).clone();
        if s.is_empty() {
            "default".to_string()
        } else {
            s
        }
    };
    let path = session_file(&hub.workspace, &session);
    let mut journal =
        ui_core::Journal::open(&path).map_err(|e| format!("写审计日志失败: {}", e))?;
    let mut payload = payload;
    payload.set("actor", Json::from(actor));
    let event = journal
        .append(kind, payload)
        .map_err(|e| format!("写审计日志失败: {}", e))?;
    Ok(event.u64_at("seq").unwrap_or(0))
}

/// 落盘失败的补账：把 intent 序号和错误原文写进当前 session journal。
///
/// 这条事件是「已经宣布要改、但最终没改成」的证据；没有它就只能靠猜。
fn audit_admin_update_error(
    hub: &Hub,
    actor: &str,
    target: &str,
    intent_seq: u64,
    error: &str,
) -> Result<u64, String> {
    audit_rbac(
        hub,
        "rbac/update-error",
        actor,
        Json::obj(vec![
            ("target", Json::from(target)),
            ("intentSeq", Json::from(intent_seq)),
            ("error", Json::from(error)),
        ]),
    )
}

/// 用户表变更的统一收尾：写审计 → 返回完整用户表 + `journalSeq`。
/// 审计失败时明确说"已生效但没记账"，不假装整体失败（文件已经改了）。
fn user_change_reply(
    stream: &mut TcpStream,
    hub: &Hub,
    actor_id: &str,
    mut payload: Json,
    users: &std::collections::BTreeMap<String, UserRecord>,
    source: UsersSource,
    rbac: &Rbac,
    intent_seq: u64,
) -> std::io::Result<()> {
    payload.set("intentSeq", Json::from(intent_seq));
    match audit_rbac(hub, "rbac/user-update", actor_id, payload) {
        Ok(seq) => {
            let mut out = users_payload(users, source, rbac);
            out.set("journalSeq", Json::from(seq));
            out.set("intentSeq", Json::from(intent_seq));
            json_response(stream, &out.to_compact())
        }
        Err(e) => json_response_status(
            stream,
            "500 Internal Server Error",
            &Json::obj(vec![
                ("ok", Json::Bool(false)),
                ("applied", Json::Bool(true)),
                ("intentSeq", Json::from(intent_seq)),
                (
                    "error",
                    Json::from(format!("用户表已更新，但审计失败: {}", e)),
                ),
            ])
            .to_compact(),
        ),
    }
}

/// owner 是管理面的根：矩阵里必须始终有 `owner`，且它必须保留管理能力
/// （`manage=true`）。否则一次整表替换或一次单角色更新就能把管理面锁死，
/// 之后没有任何身份能恢复。
fn ensure_owner_invariant(
    roles: &std::collections::BTreeMap<String, RolePerms>,
) -> Result<(), String> {
    match roles.get("owner") {
        None => Err("角色矩阵必须保留 owner 角色（不能整表删除）".to_string()),
        Some(perms) if !perms.manage => {
            Err("owner 角色的 manage 必须为 true（不能清空 owner 的管理权限）".to_string())
        }
        Some(_) => Ok(()),
    }
}

/// PUT /api/admin/roles 的两种形状：
/// - `{"roles": {...}}`：整份替换（生效用户表必须仍指向存在的角色）；
/// - `{"name": "operator", "write": true, "audit": false, "manage": false}`：改一个。
///
/// 校验用的是**生效**用户表（users.json 优先），不是 `rbac.json#users`：
/// 否则用户在 users.json 里占着某个角色，矩阵却以为没人引用它。
fn apply_role_update(
    rbac: &mut Rbac,
    users: &std::collections::BTreeMap<String, UserRecord>,
    value: &Json,
) -> Result<(), String> {
    if let Some(roles) = value.get("roles") {
        let Json::Obj(items) = roles else {
            return Err("roles 必须是对象".to_string());
        };
        let parsed = parse_roles(items)?;
        if parsed.is_empty() {
            return Err("roles 不能为空：至少保留 owner".to_string());
        }
        ensure_owner_invariant(&parsed)?;
        if let Some((id, user)) = users.iter().find(|(_, u)| !parsed.contains_key(&u.role)) {
            return Err(format!(
                "用户 {} 映射的角色 {} 会被删除，先改用户",
                id, user.role
            ));
        }
        rbac.roles = parsed;
        return Ok(());
    }
    let name = value
        .get("name")
        .and_then(Json::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("缺少 roles 对象或 name 字段")?
        .to_ascii_lowercase();
    if !valid_role_name(&name) {
        return Err(format!("非法角色名: {}（只允许字母数字 _ - .）", name));
    }
    let perms = role_perms(value, true)?;
    let mut candidate = rbac.roles.clone();
    candidate.insert(name, perms);
    ensure_owner_invariant(&candidate)?;
    rbac.roles = candidate;
    Ok(())
}

fn session_list(ws: &std::path::Path, current: &str) -> Json {
    let mut rows: Vec<Json> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(ws.join(".ui").join("sessions")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map(|x| x == "jsonl").unwrap_or(false) {
                if let Some(stem) = p.file_stem() {
                    names.push(stem.to_string_lossy().to_string());
                }
            }
        }
    }
    if ws.join(".ui").join("journal.jsonl").exists() {
        names.push("default".to_string());
    }
    for name in names {
        // 磁盘里的历史名字也要过同一道；非法/疑似凭据的名字不进 API 列表。
        if !valid_session(&name) {
            continue;
        }
        let p = session_file(ws, &name);
        let events = std::fs::read_to_string(&p)
            .map(|t| t.lines().filter(|l| !l.trim().is_empty()).count())
            .unwrap_or(0);
        let mtime = std::fs::metadata(&p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        rows.push(Json::obj(vec![
            ("name", Json::from(name.clone())),
            ("events", Json::from(events)),
            ("mtime", Json::from(mtime)),
            ("current", Json::Bool(name == current)),
        ]));
    }
    rows.sort_by(|a, b| b.u64_at("mtime").cmp(&a.u64_at("mtime")));
    Json::obj(vec![
        ("current", Json::from(current)),
        ("sessions", Json::Arr(rows)),
    ])
}

/// 把要嵌进 `<script>` 的 JSON 变安全：`<` 一律写成 `\u003c`。
///
/// 日志内容里出现 `</script>` 会提前闭合脚本：快照打不开，而且是一枚存储型 XSS。
/// JSON 里 `<` 只可能出现在字符串内部，`\u003c` 仍是合法的 JSON 转义，
/// 页面读到的值不变，但 HTML 解析器再也看不到标签边界。
fn script_safe_json(json: &str) -> String {
    json.replace('<', "\\u003c")
}

/// `/snapshot` 的完整页面：把事件日志与启动信息注入静态 HTML。
fn snapshot_page(hub: &Hub, limit: Option<usize>) -> String {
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

fn html(stream: &mut TcpStream, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn pct_decode(s: &str) -> String {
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

fn image(stream: &mut TcpStream, body: &[u8], mime: &str) -> std::io::Result<()> {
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
fn asset(stream: &mut TcpStream, body: &[u8], mime: &str) -> std::io::Result<()> {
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
fn tree_error(stream: &mut TcpStream, message: &str) -> std::io::Result<()> {
    let out = Json::obj(vec![
        ("path", Json::from("")),
        ("entries", Json::Arr(Vec::new())),
        ("error", Json::from(message)),
    ]);
    json_response(stream, &out.to_compact())
}

fn file_error(stream: &mut TcpStream, message: &str) -> std::io::Result<()> {
    let out = Json::obj(vec![
        ("ok", Json::Bool(false)),
        ("error", Json::from(message)),
    ]);
    json_response(stream, &out.to_compact())
}

/// 敏感文件的预览拒绝：正文形状与 `file_error` 一致（页面仍读 `ok/error`），
/// HTTP 状态换成 403——「存在但不给看」要和「路径不存在」分开。
fn file_forbidden(stream: &mut TcpStream, message: &str) -> std::io::Result<()> {
    let out = Json::obj(vec![
        ("ok", Json::Bool(false)),
        ("error", Json::from(message)),
    ]);
    json_response_status(stream, "403 Forbidden", &out.to_compact())
}

fn json_response(stream: &mut TcpStream, body: &str) -> std::io::Result<()> {
    json_response_status(stream, "200 OK", body)
}

fn text_response(stream: &mut TcpStream, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; version=0.0.4; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn metrics_text(hub: &Hub) -> String {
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

fn json_response_status(stream: &mut TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status,
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

/// SSE：先补历史，再持续推送。页面刷新后能把聊天恢复出来。
fn sse(stream: &mut TcpStream, hub: Arc<Hub>, query: &str) -> std::io::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_event_reaches_the_sse_log() {
        // 回归：`Hooks::on_event` 曾经是个"声明了但从不调用"的死钩子，
        // 于是网页端永远看不到 memory/used、effect/observed 这类具名事件。
        let hub = Arc::new(Hub::default());
        let mut hooks = WebHooks {
            hub: hub.clone(),
            auto_yes: true,
            ..Default::default()
        };
        hooks.on_event(&Json::obj(vec![
            ("kind", Json::from("memory/used")),
            (
                "payload",
                Json::obj(vec![
                    ("id", Json::from("m-abc123")),
                    ("reason", Json::from("keyword-match:门禁")),
                    ("tokens", Json::from(12)),
                ]),
            ),
        ]));

        let log = hub.log.lock().unwrap();
        assert_eq!(log.len(), 1, "应当恰好推一条 SSE 事件");
        let line = &log[0].1;
        assert!(
            line.contains("\"type\":\"journal\""),
            "类型应当是 journal: {}",
            line
        );
        assert!(line.contains("memory/used"), "应当带 kind: {}", line);
        assert!(line.contains("m-abc123"), "应当带 payload: {}", line);
        assert!(!line.contains("hash"), "不该把链字段推给页面: {}", line);
    }

    #[test]
    fn concurrent_push_keeps_sequence_and_subscription_lossless() {
        let hub = Arc::new(Hub::default());
        let (backlog, rx) = hub.subscribe(0);
        assert!(backlog.is_empty());
        const COUNT: u64 = 32;
        let barrier = Arc::new(std::sync::Barrier::new(COUNT as usize));
        let mut workers = Vec::new();
        for i in 0..COUNT {
            let hub = hub.clone();
            let barrier = barrier.clone();
            workers.push(std::thread::spawn(move || {
                barrier.wait();
                hub.push(Json::obj(vec![
                    ("type", Json::from("test")),
                    ("value", Json::from(i)),
                ]));
            }));
        }
        for worker in workers {
            worker.join().unwrap();
        }
        let log = hub.log.lock().unwrap();
        assert_eq!(log.len(), COUNT as usize);
        for (index, (seq, line)) in log.iter().enumerate() {
            let expected = index as u64 + 1;
            assert_eq!(*seq, expected, "日志序号必须严格递增");
            assert!(
                line.contains(&format!("\"seq\":{}", expected)),
                "事件内容与日志序号必须一致: {}",
                line
            );
        }
        drop(log);
        let mut live = Vec::new();
        for _ in 0..COUNT {
            live.push(rx.recv_timeout(std::time::Duration::from_secs(1)).unwrap());
        }
        let logged: Vec<_> = hub
            .log
            .lock()
            .unwrap()
            .iter()
            .map(|(_, line)| line.clone())
            .collect();
        assert_eq!(live, logged, "实时流必须与日志同序，且不能丢失或重复");
    }

    #[test]
    fn approval_answer_must_name_the_approval_it_answers() {
        let hub = Hub::default();
        // 没有等待者：不能说成功
        assert!(
            matches!(
                hub.answer("ap-1-0", "call-1", ApprovalResponse::allow_once()),
                Answer::Gone
            ),
            "没有等待者时不能返回成功"
        );
        let (tx, rx) = channel::<ApprovalResponse>();
        *hub.approval.lock().unwrap() = Some(PendingApproval {
            approval_id: "ap-1-0".into(),
            call_id: "call-1".into(),
            tx,
        });
        // 认错人：原审批必须被放回，继续等人，而不是被这一次点击消耗掉
        match hub.answer("ap-2-0", "call-9", ApprovalResponse::allow_session()) {
            Answer::Stale {
                expected_approval_id,
                expected_call_id,
            } => {
                assert_eq!(expected_approval_id, "ap-1-0");
                assert_eq!(expected_call_id, "call-1");
            }
            other => panic!("身份不符必须回报 Stale，拿到 {:?}", other),
        }
        assert!(
            hub.approval.lock().unwrap().is_some(),
            "被拒绝的回执不能把原审批一起丢掉"
        );
        // 点名对上：一次成功，且只成功一次
        assert!(matches!(
            hub.answer("ap-1-0", "call-1", ApprovalResponse::allow_session()),
            Answer::Accepted { .. }
        ));
        assert_eq!(rx.recv().unwrap(), ApprovalResponse::allow_session());
        assert!(
            matches!(
                hub.answer("ap-1-0", "call-1", ApprovalResponse::deny()),
                Answer::Gone
            ),
            "第二次回答必须失败"
        );

        let (tx, rx) = channel::<ApprovalResponse>();
        *hub.approval.lock().unwrap() = Some(PendingApproval {
            approval_id: "ap-3-0".into(),
            call_id: "call-3".into(),
            tx,
        });
        drop(rx);
        assert!(
            matches!(
                hub.answer("ap-3-0", "call-3", ApprovalResponse::allow_once()),
                Answer::Gone
            ),
            "接收端断开必须返回失败"
        );
    }

    #[test]
    fn web_surface_redacts_before_it_leaves_the_process() {
        // 回归（2026-11-20 发现）：journal 已经脱敏，但 SSE 与 /snapshot 原样带出凭据。
        // /snapshot 是**可分享**的 HTML，所以"屏幕上看得到"和"文件里存着"是两件事。
        // 夹具：AWS 形状，故意写成假值（allowlist secret）。
        const CANARY: &str = "AKIAWEBREDACTTESTCANARY"; // allowlist secret（测试夹具，非真凭据）
        let hub = Arc::new(Hub::default());
        hub.push(Json::obj(vec![
            ("type", Json::from("tool")),
            ("name", Json::from("shell")),
            ("detail", Json::from(format!("export KEY={}", CANARY))),
        ]));

        {
            let log = hub.log.lock().unwrap();
            assert_eq!(log.len(), 1);
            let line = &log[0].1;
            assert!(!line.contains(CANARY), "SSE 事件不能带明文：{}", line);
            assert!(line.contains("redacted"), "应当标出抹过几处：{}", line);
        }

        // 点开「展开」看到的全文是第二处，同样要抹
        let id = hub
            .store_tool_redacted(
                "shell",
                &ToolResult::ok(format!("cat .env\nKEY={}", CANARY)),
            )
            .0;
        let tools = hub.tools.lock().unwrap();
        let text = tools[(id - 1) as usize].str_at("text").unwrap_or("");
        assert!(!text.contains(CANARY), "工具全文库不能带明文：{}", text);
        assert!(text.contains("[REDACTED"), "应当替换成标记：{}", text);
    }

    #[test]
    fn model_delta_text_never_reaches_sse_or_snapshot() {
        const AWS_CANARY: &str = "AKIAWEBDELTATEST123456"; // allowlist secret（测试夹具，非真凭据）
        const PEM_BODY: &str = "WEBPEMDELTATESTCANARY"; // allowlist secret（测试夹具，非真凭据）
        let pem = format!(
            "-----BEGIN RSA PRIVATE KEY-----\n{}\n-----END RSA PRIVATE KEY-----", // allowlist secret（测试夹具，非真凭据）
            PEM_BODY
        );
        let streamed = format!("before {} middle {} after", AWS_CANARY, pem);
        let hub = Arc::new(Hub::default());
        let mut hooks = WebHooks {
            hub: hub.clone(),
            auto_yes: true,
            ..Default::default()
        };

        // 故意按 7 字节切开：AWS 前缀、私钥头、正文都会跨事件。
        for chunk in streamed.as_bytes().chunks(7) {
            hooks.on_delta(std::str::from_utf8(chunk).unwrap());
        }
        let before_boundary = hub.log.lock().unwrap().to_vec();
        assert_eq!(before_boundary.len(), 1, "首个增量只发布一条固定提示");
        assert!(before_boundary[0].1.contains(DELTA_SAFE_NOTICE));
        assert!(!before_boundary[0].1.contains(&streamed));

        hooks.on_event(&Json::obj(vec![
            ("kind", Json::from("model/response")),
            ("payload", Json::obj(vec![("content", Json::from("done"))])),
        ]));
        // 权威 assistant 仍走 Hub 的整体脱敏；delta 只允许固定安全提示。
        hooks.on_assistant(&streamed);
        let logged = hub
            .log
            .lock()
            .unwrap()
            .iter()
            .map(|(_, line)| line.clone())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(logged.contains("\"type\":\"delta\""), "{}", logged);
        assert!(logged.contains(DELTA_SAFE_NOTICE), "{}", logged);
        assert!(logged.contains("[REDACTED:"), "{}", logged);
        let delta_text = hub
            .log
            .lock()
            .unwrap()
            .iter()
            .filter_map(|(_, line)| ui_core::json::parse(line).ok())
            .filter(|event| event.str_at("type") == Some("delta"))
            .filter_map(|event| event.str_at("text").map(str::to_string))
            .collect::<String>();
        assert_eq!(delta_text, DELTA_SAFE_NOTICE, "delta 不能带模型正文");
        assert!(
            !logged.contains(AWS_CANARY),
            "SSE 日志不能带 AWS 明文: {}",
            logged
        );
        assert!(
            !logged.contains(PEM_BODY),
            "SSE 日志不能带 PEM 正文: {}",
            logged
        );

        let snapshot = snapshot_page(&hub, None);
        assert!(!snapshot.contains(AWS_CANARY), "可分享快照不能带 AWS 明文");
        assert!(!snapshot.contains(PEM_BODY), "可分享快照不能带 PEM 正文");
    }

    #[test]
    fn secret_split_across_tasks_cannot_be_reconstructed() {
        const CANARY: &str = "AKIAWEBCROSSTASKTEST12"; // allowlist secret（测试夹具，非真凭据）
        let hub = Arc::new(Hub::default());
        for chunk in [&CANARY[..4], &CANARY[4..]] {
            let mut hooks = WebHooks {
                hub: hub.clone(),
                auto_yes: true,
                ..Default::default()
            };
            hooks.on_delta(chunk);
            hooks.on_budget(1, 1);
        }
        let logged = hub
            .log
            .lock()
            .unwrap()
            .iter()
            .map(|(_, line)| line.clone())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(logged.matches(DELTA_SAFE_NOTICE).count(), 2, "{}", logged);
        assert!(
            !logged.contains(CANARY),
            "跨任务分片也不能拼回明文: {}",
            logged
        );
        assert!(
            !logged.contains("AKIA"),
            "AWS 前缀也不能出现在 delta: {}",
            logged
        );
    }

    #[test]
    fn authoritative_assistant_replaces_the_safe_delta_notice() {
        const CANARY: &str = "AKIAWEBASSISTANTTEST12"; // allowlist secret（测试夹具，非真凭据）
        let hub = Arc::new(Hub::default());
        let mut hooks = WebHooks {
            hub: hub.clone(),
            auto_yes: true,
            ..Default::default()
        };
        hooks.on_delta(&CANARY[..8]);
        hooks.on_delta(&CANARY[8..]);
        hooks.on_assistant("最终回复");

        let log = hub.log.lock().unwrap();
        assert_eq!(log.len(), 2, "固定提示与最终 assistant 各一条");
        assert!(log[0].1.contains("\"type\":\"delta\""), "{}", log[0].1);
        assert!(log[1].1.contains("\"type\":\"assistant\""), "{}", log[1].1);
        assert!(
            !log.iter().any(|(_, line)| line.contains(CANARY)),
            "{}",
            log[1].1
        );
    }

    #[test]
    fn model_error_boundary_emits_only_a_safe_notice() {
        const CANARY: &str = "AKIAWEBERRORTEST123456"; // allowlist secret（测试夹具，非真凭据）
        let hub = Arc::new(Hub::default());
        let mut hooks = WebHooks {
            hub: hub.clone(),
            auto_yes: true,
            ..Default::default()
        };
        hooks.on_delta(&CANARY[..9]);
        hooks.on_delta(&CANARY[9..]);
        hooks.flush_pending_delta();
        hooks.flush_pending_delta();

        let log = hub.log.lock().unwrap();
        assert_eq!(log.len(), 1, "同一预览不能重复发布");
        assert!(
            !log[0].1.contains(CANARY),
            "模型失败也不能带出明文: {}",
            log[0].1
        );
        assert!(log[0].1.contains(DELTA_SAFE_NOTICE), "{}", log[0].1);
    }

    #[test]
    fn assistant_stream_state_is_shared_across_tasks() {
        const AWS: &str = "AKIAWEBASSISTANTTEST12"; // allowlist secret（测试夹具，非真凭据）
        const PEM_BODY: &str = "WEBASSISTANTPEMCANARY"; // allowlist secret（假私钥正文，非真凭据）
        let hub = Arc::new(Hub::default());
        for chunk in [&AWS[..12], &AWS[12..]] {
            let mut hooks = WebHooks {
                hub: hub.clone(),
                auto_yes: true,
                ..Default::default()
            };
            hooks.on_assistant(chunk);
        }
        let pem = format!(
            "-----BEGIN RSA PRIVATE KEY-----\n{}\n-----END RSA PRIVATE KEY-----", // allowlist secret（假私钥块）
            PEM_BODY
        ); // allowlist secret（测试夹具，非真凭据）
        let split = pem.find(PEM_BODY).unwrap() + PEM_BODY.len() / 2;
        for chunk in [&pem[..split], &pem[split..]] {
            let mut hooks = WebHooks {
                hub: hub.clone(),
                auto_yes: true,
                ..Default::default()
            };
            hooks.on_assistant(chunk);
        }
        let logged = hub
            .log
            .lock()
            .unwrap()
            .iter()
            .map(|(_, line)| line.clone())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !logged.contains(AWS),
            "跨任务 assistant 不能拼回 AWS: {}",
            logged
        );
        assert!(
            !logged.contains("TANTTEST12"),
            "AWS 尾片也不能单独泄漏: {}",
            logged
        );
        assert!(
            !logged.contains(PEM_BODY),
            "跨任务 assistant 不能泄漏 PEM 正文: {}",
            logged
        );
        assert!(
            !logged.contains(&PEM_BODY[PEM_BODY.len() / 2..]),
            "PEM 后半正文也不能单独泄漏: {}",
            logged
        );
        assert!(logged.contains("[REDACTED:"), "{}", logged);
    }

    #[test]
    fn tool_detail_and_full_output_share_cross_event_redaction_state() {
        const TOKEN: &str = "abcd+efghijklmnopqrstuvwxyz"; // allowlist secret（测试夹具，非真凭据）
        for full_first in [false, true] {
            let hub = Hub::default();
            let id = if full_first {
                let id = hub
                    .store_tool_redacted("shell", &ToolResult::ok("Bearer "))
                    .0;
                hub.push(Json::obj(vec![
                    ("type", Json::from("tool")),
                    ("detail", Json::from(TOKEN)),
                ]));
                id
            } else {
                hub.push(Json::obj(vec![
                    ("type", Json::from("tool")),
                    ("detail", Json::from("Bearer ")),
                ]));
                hub.store_tool_redacted("shell", &ToolResult::ok(TOKEN)).0
            };
            let full = hub.tool(id).unwrap().to_compact();
            let logged = hub
                .log
                .lock()
                .unwrap()
                .iter()
                .map(|(_, line)| line.clone())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(!logged.contains(TOKEN), "SSE/backlog 拼回凭据: {}", logged);
            assert!(!full.contains(TOKEN), "/api/tool 拼回凭据: {}", full);
            assert!(
                format!("{}\n{}", logged, full).contains("[REDACTED:auth header]"),
                "logged={} full={}",
                logged,
                full
            );
        }
    }

    #[test]
    fn assistant_and_user_events_share_cross_event_redaction_state() {
        const TOKEN: &str = "abcd+efghijklmnopqrstuvwxyz"; // allowlist secret（测试夹具，非真凭据）
        let hub = Hub::default();
        hub.push(Json::obj(vec![
            ("type", Json::from("user")),
            ("text", Json::from("Bearer ")),
        ]));
        hub.push_assistant(TOKEN);
        let logged = hub
            .log
            .lock()
            .unwrap()
            .iter()
            .map(|(_, line)| line.clone())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !logged.contains(TOKEN),
            "跨助手/用户出口拼回凭据: {}",
            logged
        );
        assert!(logged.contains("[REDACTED:auth header]"), "{}", logged);
    }

    #[test]
    fn approval_hook_emits_one_addressed_receipt() {
        let hub = Arc::new(Hub::default());
        let mut hooks = WebHooks {
            hub: hub.clone(),
            auto_yes: false,
            ..Default::default()
        };
        let req = ApprovalRequest {
            approval_id: "ap-7-0".into(),
            call_id: "call-42".into(),
            tool: "shell".into(),
            args: Json::Null,
            effects: Vec::new(),
            reason: "test".into(),
        };
        let worker = std::thread::spawn(move || hooks.on_approval(&req));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        while hub.approval.lock().unwrap().is_none() {
            assert!(std::time::Instant::now() < deadline, "审批等待者未及时注册");
            std::thread::yield_now();
        }
        // 页面把 approvalId + callId 一起带回来，服务端才知道答的是哪一张卡
        assert!(matches!(
            hub.answer("ap-7-0", "call-42", ApprovalResponse::allow_session()),
            Answer::Accepted { .. }
        ));
        assert_eq!(worker.join().unwrap(), ApprovalResponse::allow_session());
        let log = hub.log.lock().unwrap();
        let receipts: Vec<_> = log
            .iter()
            .filter(|(_, line)| line.contains("\"type\":\"approved\""))
            .collect();
        assert_eq!(receipts.len(), 1, "一次审批只能有一条权威回执");
        assert!(receipts[0].1.contains("\"callId\":\"call-42\""));
        assert!(receipts[0].1.contains("\"approvalId\":\"ap-7-0\""));
        assert!(receipts[0].1.contains("\"verdict\":\"allow\""));
        // 作用域必须原样传出去：allow-session 不是 allow-once
        assert!(receipts[0].1.contains("\"scope\":\"session\""));
        // 人当场按下的按钮：不该被标成"代答"
        assert!(
            !receipts[0].1.contains("\"via\""),
            "人表态的回执不该有 via: {}",
            receipts[0].1
        );
        let asks: Vec<_> = log
            .iter()
            .filter(|(_, line)| line.contains("\"type\":\"approval\""))
            .collect();
        assert_eq!(asks.len(), 1);
        assert!(asks[0].1.contains("\"approvalId\":\"ap-7-0\""));
        drop(log);
        assert!(hub.approval.lock().unwrap().is_none(), "答完必须清空等待槽");
    }

    /// 页面那句"审批结果：deny"也可能是我们没听懂那句话：`via` 要一路带到 SSE，
    /// 否则只有日志能分辨"有人说不"和"没人答对"，界面上仍然在骗人。
    #[test]
    fn unrecognized_verdict_reaches_the_page_as_provenance() {
        let hub = Arc::new(Hub::default());
        let mut hooks = WebHooks {
            hub: hub.clone(),
            auto_yes: false,
            ..Default::default()
        };
        let req = ApprovalRequest {
            approval_id: "ap-8-0".into(),
            call_id: "call-43".into(),
            tool: "shell".into(),
            args: Json::Null,
            effects: Vec::new(),
            reason: "test".into(),
        };
        let worker = std::thread::spawn(move || hooks.on_approval(&req));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        while hub.approval.lock().unwrap().is_none() {
            assert!(std::time::Instant::now() < deadline, "审批等待者未及时注册");
            std::thread::yield_now();
        }
        assert!(matches!(
            hub.answer(
                "ap-8-0",
                "call-43",
                ApprovalResponse::parse_verdict("yes-pls")
            ),
            Answer::Accepted { .. }
        ));
        let answer = worker.join().unwrap();
        assert_eq!(answer.decision, Decision::Deny, "听不懂仍旧按拒绝");
        assert_eq!(answer.via, Some("unknown-word"));
        let log = hub.log.lock().unwrap();
        let line = log
            .iter()
            .rev()
            .find(|(_, l)| l.contains("\"type\":\"approved\""))
            .map(|(_, l)| l.clone())
            .expect("要有回执");
        assert!(line.contains("\"via\":\"unknown-word\""), "{}", line);
    }

    #[test]
    fn queued_tasks_can_be_cancelled_before_the_worker_starts() {
        let hub = Hub::default();
        let first = hub.new_task("第一条".into());
        let second = hub.new_task("第二条".into());
        assert_eq!(hub.enqueue(&first), 0, "第一条下一个就轮到");
        assert_eq!(hub.enqueue(&second), 1, "第二条排在后面");
        match hub.cancel_task(Some(&second.id)) {
            Cancelled::Queued(ids) => assert_eq!(ids, vec!["t2".to_string()]),
            other => panic!("撤排队中的必须回报 Queued，拿到 {:?}", other),
        }
        assert_eq!(hub.take_queued().map(|t| t.id), Some("t1".to_string()));
        assert!(
            hub.take_queued().is_none(),
            "排队中被取消的任务不能被 worker 再次捡起"
        );
        assert!(
            !first.cancel.is_cancelled(),
            "取消第二条绝不能把第一条也标成已取消"
        );
        assert!(
            second.cancel.is_cancelled(),
            "撤掉的任务自己要带已取消的令牌"
        );
        // 撤掉的这笔必须留下账：worker 醒来时按它补 turn/skipped，
        // 否则日志里只能看到「没做」，分不清是撤了、丢了、还是根本没提交。
        let skipped = hub.take_skipped();
        assert_eq!(skipped.len(), 1, "排队取消要留下一笔账");
        assert_eq!(skipped[0].0, "t2");
        assert_eq!(skipped[0].1, "第二条", "账上得写清撤掉的是哪句话");
        assert_eq!(
            skipped[0].2, "",
            "测试 Hub 没有会话时保留空值，由 worker 归一化"
        );
        assert!(
            hub.take_skipped().is_empty(),
            "取走即清空：同一笔不能记两次"
        );
    }

    #[test]
    fn credential_shaped_session_names_are_rejected_and_not_listed() {
        const SECRET_NAME: &str = "AKIAWEBASSISTANTTEST12"; // allowlist secret（测试夹具，非真凭据）
        assert!(!valid_session(SECRET_NAME));
        assert!(valid_session("alpha-1"));
        let ws = temp_workspace("session-name-redaction");
        std::fs::create_dir_all(ws.join(".ui/sessions")).unwrap();
        std::fs::write(session_file(&ws, SECRET_NAME), "").unwrap();
        let listed = session_list(&ws, "default").to_compact();
        assert!(!listed.contains(SECRET_NAME), "{}", listed);
    }

    #[test]
    fn queued_cancellation_keeps_the_tasks_original_session() {
        let hub = Hub::default();
        *hub.session.lock().unwrap() = "alpha".to_string();
        let first = hub.new_task("A 会话".into());
        *hub.pending_session.lock().unwrap() = Some("beta".to_string());
        let second = hub.new_task("B 会话".into());
        assert_eq!(first.session, "alpha");
        assert_eq!(second.session, "beta");
        hub.enqueue(&first);
        hub.enqueue(&second);
        assert!(matches!(hub.cancel_task(None), Cancelled::Queued(_)));
        let skipped = hub.take_skipped();
        assert_eq!(skipped.len(), 2);
        assert!(skipped
            .iter()
            .any(|(id, _, session)| id == "t1" && session == "alpha"));
        assert!(skipped
            .iter()
            .any(|(id, _, session)| id == "t2" && session == "beta"));
    }

    #[test]
    fn tool_summary_and_full_text_share_one_redaction_stream() {
        let hub = Arc::new(Hub::default());
        let mut hooks = WebHooks {
            hub: Arc::clone(&hub),
            ..Default::default()
        };
        hooks.on_tool("shell", &Json::Null, &ToolResult::ok("B"));
        hooks.on_tool(
            "shell",
            &Json::Null,
            &ToolResult::ok("earer abcd+efghijklmnopqrstuvwxyz"), // allowlist secret（测试夹具，非真凭据）
        );

        let full = hub
            .tools
            .lock()
            .unwrap()
            .iter()
            .filter_map(|item| item.str_at("text"))
            .collect::<String>();
        assert!(
            !full.contains("Bearer abcd+efghijklmnopqrstuvwxyz"),
            "{}",
            full
        ); // allowlist secret（测试夹具，非真凭据）
        assert!(full.contains("[REDACTED:"), "{}", full);

        let mut details = String::new();
        for (_, line) in hub.log.lock().unwrap().iter() {
            if let Ok(event) = ui_core::json::parse(line) {
                if event.str_at("type") == Some("tool") {
                    details.push_str(event.str_at("detail").unwrap_or(""));
                }
            }
        }
        assert!(
            !details.contains("Bearer abcd+efghijklmnopqrstuvwxyz"),
            "{}",
            details
        ); // allowlist secret（测试夹具，非真凭据）
        assert!(details.contains("[REDACTED:"), "{}", details);
    }

    #[test]
    fn failed_tool_summary_prefers_the_safe_error_and_keeps_full_stdout() {
        let hub = Arc::new(Hub::default());
        let mut hooks = WebHooks {
            hub: Arc::clone(&hub),
            ..Default::default()
        };
        hooks.on_tool(
            "shell",
            &Json::Null,
            &ToolResult {
                ok: false,
                content: "stdout before failure".to_string(),
                error: Some("退出码 7".to_string()),
                meta: Json::Obj(vec![]),
            },
        );

        let event = hub_lock(&hub.log)
            .iter()
            .filter_map(|(_, line)| ui_core::json::parse(line).ok())
            .find(|event| event.str_at("type") == Some("tool"))
            .expect("必须发布工具摘要");
        assert_eq!(event.str_at("detail"), Some("退出码 7"));
        let full = hub_lock(&hub.tools)
            .iter()
            .filter_map(|item| item.str_at("text"))
            .collect::<String>();
        assert!(full.contains("stdout before failure"), "{}", full);
        assert!(full.contains("退出码 7"), "{}", full);
    }

    #[test]
    fn unknown_tool_names_share_the_full_output_redaction_stream() {
        let hub = Arc::new(Hub::default());
        let mut hooks = WebHooks {
            hub: hub.clone(),
            ..WebHooks::default()
        };
        hooks.on_tool("AKI", &Json::Null, &ToolResult::ok("first"));
        hooks.on_tool(
            "AWEBASSISTANTTEST12", // allowlist secret（测试夹具，非真凭据）
            &Json::Null,
            &ToolResult::ok("second"),
        );
        let logged = hub_lock(&hub.log);
        let names = logged
            .iter()
            .filter_map(|(_, line)| ui_core::json::parse(line).ok())
            .filter(|event| event.str_at("type") == Some("tool"))
            .filter_map(|event| event.str_at("name").map(str::to_string))
            .collect::<String>();
        assert!(!names.contains("AKIAWEBASSISTANTTEST12"), "{}", names); // allowlist secret（测试夹具，非真凭据）
        assert!(names.contains("[REDACTED:aws key]"), "{}", names);
        let details = logged
            .iter()
            .filter_map(|(_, line)| ui_core::json::parse(line).ok())
            .filter(|event| event.str_at("type") == Some("tool"))
            .filter_map(|event| event.str_at("detail").map(str::to_string))
            .collect::<String>();
        assert_eq!(details, "firstsecond");
    }

    #[test]
    fn next_task_switches_back_when_skipped_audit_moved_the_agent_journal() {
        let ws = temp_workspace("queued-session-repair");
        std::fs::create_dir_all(ws.join(".ui/sessions")).unwrap();
        let alpha = session_file(&ws, "alpha");
        let beta = session_file(&ws, "beta");
        let scenario = Json::obj(vec![
            ("model", Json::from("scripted")),
            (
                "steps",
                Json::Arr(vec![Json::obj(vec![("content", Json::from("好了"))])]),
            ),
        ]);
        let model = ui_core::ScriptedModel::from_json(&scenario).unwrap();
        let journal = ui_core::Journal::open(&alpha).unwrap();
        let mut agent = Agent::new(
            journal,
            Box::new(model),
            ws.clone(),
            ui_core::Limits::default(),
        );

        let mut hub = Hub::default();
        hub.workspace = ws.clone();
        *hub.session.lock().unwrap() = "alpha".to_string();
        let hub = Arc::new(hub);

        // 模拟 worker 补记 beta 的排队取消：Agent 已切走，Hub 名称仍是 alpha。
        agent.switch_journal(&beta).unwrap();
        agent
            .log_event(
                "turn/skipped",
                Json::obj(vec![
                    ("task", Json::from("cancelled-beta")),
                    ("session", Json::from("beta")),
                    ("text", Json::from("撤销的任务")),
                ]),
            )
            .unwrap();
        assert_eq!(agent.journal_path(), beta.as_path());
        assert_eq!(hub_lock(&hub.session).as_str(), "alpha");

        assert!(switch_agent_to_task_session(&mut agent, &hub, "alpha").unwrap());
        assert_eq!(agent.journal_path(), alpha.as_path());
        assert_eq!(hub_lock(&hub.session).as_str(), "alpha");
        assert!(!switch_agent_to_task_session(&mut agent, &hub, "alpha").unwrap());
        agent
            .log_event(
                "turn/start",
                Json::obj(vec![("task", Json::from("next-alpha"))]),
            )
            .unwrap();

        let alpha_text = std::fs::read_to_string(&alpha).unwrap_or_default();
        let beta_text = std::fs::read_to_string(&beta).unwrap_or_default();
        assert!(alpha_text.contains("next-alpha"), "{}", alpha_text);
        assert!(!alpha_text.contains("cancelled-beta"), "{}", alpha_text);
        assert!(beta_text.contains("cancelled-beta"), "{}", beta_text);
        assert!(!beta_text.contains("next-alpha"), "{}", beta_text);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_aliases_cannot_bypass_blocked_workspace_directories() {
        let ws = temp_workspace("blocked-directory-alias");
        std::fs::create_dir_all(ws.join("src")).unwrap();
        std::fs::write(ws.join("src/ok.txt"), "ok\n").unwrap();
        for dir in ["target", "node_modules"] {
            std::fs::create_dir_all(ws.join(dir)).unwrap();
            std::fs::write(ws.join(dir).join("artifact.txt"), "blocked\n").unwrap();
            let alias = ws.join(format!("alias-{}", dir));
            std::os::unix::fs::symlink(ws.join(dir), &alias).unwrap();
            assert!(resolve_in_workspace(&ws, &format!("{}/artifact.txt", dir)).is_err());
            assert!(
                resolve_in_workspace(&ws, alias.file_name().unwrap().to_str().unwrap()).is_err()
            );
            assert!(blocked_entry(
                &ws,
                &alias,
                alias.file_name().unwrap().to_str().unwrap()
            ));
        }
        assert!(resolve_in_workspace(&ws, "src/ok.txt").is_ok());
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn failed_hub_preparation_keeps_agent_and_hub_on_the_current_session() {
        const BODY: &str = "c2VjcmV0LWJvZHktdGVzdA==";
        let ws = temp_workspace("hub-session-prepare-failure");
        std::fs::create_dir_all(ws.join(".ui/sessions")).unwrap();
        let alpha = session_file(&ws, "alpha");
        let scenario = Json::obj(vec![
            ("model", Json::from("scripted")),
            ("steps", Json::Arr(vec![])),
        ]);
        let model = ui_core::ScriptedModel::from_json(&scenario).unwrap();
        let journal = ui_core::Journal::open(&alpha).unwrap();
        let mut agent = Agent::new(
            journal,
            Box::new(model),
            ws.clone(),
            ui_core::Limits::default(),
        );
        let mut hub = Hub::default();
        hub.workspace = ws.clone();
        *hub.session.lock().unwrap() = "alpha".to_string();
        *hub.redaction_path.lock().unwrap() = Some(journal_state_key(&alpha));
        *hub.pending_session.lock().unwrap() = Some("gamma".to_string());
        let hub = Arc::new(hub);
        hub.push_assistant("-----BEGIN PRIVATE KEY-----"); // allowlist secret（测试夹具，非真凭据）
        let before_log = hub_lock(&hub.log).clone();
        let before_snapshots = hub_lock(&hub.redaction_streams).len();
        let before_identity = agent.journal.stream_identity();

        let error = switch_agent_to_task_session_with(&mut agent, &hub, "beta", |_, _| {
            Err(AgentError::Journal(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "injected target restore failure",
            )))
        })
        .unwrap_err();
        assert!(error.contains("injected target restore failure"), "{}", error);
        assert_eq!(agent.journal_path(), alpha.as_path());
        assert_eq!(agent.journal.stream_identity(), before_identity);
        assert_eq!(hub_lock(&hub.session).as_str(), "alpha");
        assert_eq!(
            hub_lock(&hub.redaction_path).as_deref(),
            Some(journal_state_key(&alpha).as_path())
        );
        assert_eq!(
            hub_lock(&hub.pending_session).as_deref(),
            Some("gamma")
        );
        assert_eq!(*hub_lock(&hub.log), before_log);
        assert_eq!(hub_lock(&hub.redaction_streams).len(), before_snapshots);

        // 准备失败不能清掉当前会话的活动威胁边界。
        hub.push_assistant(BODY);
        assert!(!hub_lock(&hub.log)
            .iter()
            .any(|(_, line)| line.contains(BODY)));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn hub_restores_pem_suppression_when_switching_back_to_a_session() {
        const BODY: &str = "c2VjcmV0LWJvZHktdGVzdA==";
        let ws = temp_workspace("hub-session-pem-state");
        std::fs::create_dir_all(ws.join(".ui/sessions")).unwrap();
        let alpha = session_file(&ws, "alpha");
        let scenario = Json::obj(vec![
            ("model", Json::from("scripted")),
            ("steps", Json::Arr(vec![])),
        ]);
        let model = ui_core::ScriptedModel::from_json(&scenario).unwrap();
        let journal = ui_core::Journal::open(&alpha).unwrap();
        let mut agent = Agent::new(
            journal,
            Box::new(model),
            ws.clone(),
            ui_core::Limits::default(),
        );
        let mut hub = Hub::default();
        hub.workspace = ws.clone();
        *hub.session.lock().unwrap() = "alpha".to_string();
        *hub.redaction_path.lock().unwrap() = Some(journal_state_key(&alpha));
        let hub = Arc::new(hub);

        // 非空日志：旧实现会在切走后用 beta 的 identity 保存 alpha 的 Hub 流，
        // 切回来时身份必失配，PEM 抑制状态被持久日志里的 clear 覆盖。
        agent
            .log_event(
                "model/response",
                Json::obj(vec![("content", Json::from("neutral alpha event"))]),
            )
            .unwrap();
        hub.push_assistant("-----BEGIN PRIVATE KEY-----"); // allowlist secret（测试夹具，非真凭据）
        assert!(switch_agent_to_task_session(&mut agent, &hub, "beta").unwrap());
        assert!(switch_agent_to_task_session(&mut agent, &hub, "alpha").unwrap());
        hub.push_assistant(BODY);

        let logged = hub
            .log
            .lock()
            .unwrap()
            .iter()
            .map(|(_, line)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!logged.contains(BODY), "{}", logged);
    }

    #[test]
    fn hub_restart_restores_split_credential_state_from_the_journal() {
        const TAIL: &str = "AWEBASSISTANTTEST12"; // allowlist secret（测试夹具，非真凭据）
        let ws = temp_workspace("hub-restart-credential-state");
        let path = ws.join(".ui/journal.jsonl");
        let mut journal = ui_core::Journal::open(&path).unwrap();
        journal
            .append(
                "model/response",
                Json::obj(vec![("content", Json::from("AKI"))]),
            )
            .unwrap();
        drop(journal);

        let hub = Arc::new(Hub::default());
        *hub_lock(&hub.redaction_stream) =
            restore_hub_stream_from_journal(&path).expect("必须恢复持久威胁状态");
        replay_journal_into_hub_mode(&hub, &path, true);
        hub.push_assistant(TAIL);
        let logged = hub_lock(&hub.log)
            .iter()
            .map(|(_, line)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!logged.contains(TAIL), "Hub 重启后泄漏拆分凭据: {}", logged);
        assert!(logged.contains("[REDACTED:aws key]"), "{}", logged);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn hub_restart_restores_pem_state_and_replay_does_not_consume_it() {
        const BODY: &str = "WEBHUBRESTARTPEMCANARY"; // allowlist secret（假私钥正文，非真凭据）
        let ws = temp_workspace("hub-restart-pem-state");
        let path = ws.join(".ui/journal.jsonl");
        let mut journal = ui_core::Journal::open(&path).unwrap();
        journal
            .append(
                "model/response",
                Json::obj(vec![(
                    "content",
                    Json::from("-----BEGIN PRIVATE KEY-----"), // allowlist secret（假私钥头）
                )]),
            )
            .unwrap();
        journal
            .append(
                "model/response",
                Json::obj(vec![("content", Json::from("safe replay text"))]),
            )
            .unwrap();
        drop(journal);

        let hub = Arc::new(Hub::default());
        *hub_lock(&hub.redaction_stream) =
            restore_hub_stream_from_journal(&path).expect("必须恢复 PEM 状态");
        replay_journal_into_hub_mode(&hub, &path, true);
        hub.push_assistant(&format!("{}\n-----END PRIVATE KEY-----", BODY)); // allowlist secret（假私钥尾）
        let logged = hub_lock(&hub.log)
            .iter()
            .map(|(_, line)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !logged.contains(BODY),
            "Hub 重启后泄漏 PEM 正文: {}",
            logged
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn session_switch_restores_journal_state_without_an_in_process_snapshot() {
        const TAIL: &str = "AWEBASSISTANTTEST12"; // allowlist secret（测试夹具，非真凭据）
        let ws = temp_workspace("hub-session-durable-state");
        std::fs::create_dir_all(ws.join(".ui/sessions")).unwrap();
        let alpha = session_file(&ws, "alpha");
        let beta = session_file(&ws, "beta");
        let mut persisted = ui_core::Journal::open(&alpha).unwrap();
        persisted
            .append(
                "model/response",
                Json::obj(vec![("content", Json::from("AKI"))]),
            )
            .unwrap();
        drop(persisted);
        let scenario = Json::obj(vec![
            ("model", Json::from("scripted")),
            ("steps", Json::Arr(vec![])),
        ]);
        let model = ui_core::ScriptedModel::from_json(&scenario).unwrap();
        let mut agent = Agent::new(
            ui_core::Journal::open(&beta).unwrap(),
            Box::new(model),
            ws.clone(),
            ui_core::Limits::default(),
        );
        let mut hub = Hub::default();
        hub.workspace = ws;
        *hub.session.lock().unwrap() = "beta".to_string();
        *hub.redaction_path.lock().unwrap() = Some(journal_state_key(&beta));
        let hub = Arc::new(hub);

        assert!(switch_agent_to_task_session(&mut agent, &hub, "alpha").unwrap());
        hub.push_assistant(TAIL);
        let logged = hub_lock(&hub.log)
            .iter()
            .map(|(_, line)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!logged.contains(TAIL), "跨进程会话状态恢复失败: {}", logged);
    }

    #[test]
    fn session_switch_discards_a_snapshot_changed_by_another_writer() {
        const TAIL: &str = "AWEBASSISTANTTEST12"; // allowlist secret（测试夹具，非真凭据）
        let ws = temp_workspace("hub-session-external-writer");
        std::fs::create_dir_all(ws.join(".ui/sessions")).unwrap();
        let alpha = session_file(&ws, "alpha");
        let scenario = Json::obj(vec![
            ("model", Json::from("scripted")),
            ("steps", Json::Arr(vec![])),
        ]);
        let model = ui_core::ScriptedModel::from_json(&scenario).unwrap();
        let mut agent = Agent::new(
            ui_core::Journal::open(&alpha).unwrap(),
            Box::new(model),
            ws.clone(),
            ui_core::Limits::default(),
        );
        let mut hub = Hub::default();
        hub.workspace = ws.clone();
        *hub.session.lock().unwrap() = "alpha".to_string();
        *hub.redaction_path.lock().unwrap() = Some(journal_state_key(&alpha));
        let hub = Arc::new(hub);

        assert!(switch_agent_to_task_session(&mut agent, &hub, "beta").unwrap());
        let mut external = ui_core::Journal::open(&alpha).unwrap();
        external
            .append(
                "model/response",
                Json::obj(vec![("content", Json::from("AKI"))]),
            )
            .unwrap();
        drop(external);
        assert!(switch_agent_to_task_session(&mut agent, &hub, "alpha").unwrap());
        hub.push_assistant(TAIL);

        let logged = hub_lock(&hub.log)
            .iter()
            .map(|(_, line)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !logged.contains(TAIL),
            "旧会话快照覆盖跨进程状态: {}",
            logged
        );
        assert!(logged.contains("[REDACTED:aws key]"), "{}", logged);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn hub_publishes_only_journal_safe_content_after_an_external_writer() {
        const TAIL: &str = "AWEBASSISTANTTEST12"; // allowlist secret（测试夹具，非真凭据）
        let ws = temp_workspace("hub-live-external-writer");
        let path = ws.join(".ui/journal.jsonl");
        let scenario = Json::obj(vec![
            ("model", Json::from("scripted")),
            (
                "steps",
                Json::Arr(vec![Json::obj(vec![("content", Json::from(TAIL))])]),
            ),
        ]);
        let model = ui_core::ScriptedModel::from_json(&scenario).unwrap();
        let mut agent = Agent::new(
            ui_core::Journal::open(&path).unwrap(),
            Box::new(model),
            ws.clone(),
            ui_core::Limits::default(),
        );
        let mut external = ui_core::Journal::open(&path).unwrap();
        external
            .append(
                "model/response",
                Json::obj(vec![("content", Json::from("AKI"))]),
            )
            .unwrap();
        drop(external);
        let hub = Arc::new(Hub::default());
        *hub_lock(&hub.session) = "alpha".to_string();
        let mut hooks = WebHooks {
            hub: hub.clone(),
            ..Default::default()
        };
        agent.run_turn("continue", &mut hooks).unwrap();

        let logged = hub_lock(&hub.log)
            .iter()
            .map(|(_, line)| line.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !logged.contains(TAIL),
            "Hub 绕过了 Journal 已恢复的跨进程状态: {}",
            logged
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn hub_push_waits_for_the_session_state_lock() {
        let hub = Arc::new(Hub::default());
        let serial = hub_lock(&hub.redaction_lock);
        let (started_tx, started_rx) = channel();
        let (done_tx, done_rx) = channel();
        let threaded = hub.clone();
        let worker = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            threaded.push(Json::obj(vec![
                ("type", Json::from("assistant")),
                ("text", Json::from("AKI")),
            ]));
            done_tx.send(()).unwrap();
        });
        started_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert!(matches!(
            done_rx.recv_timeout(std::time::Duration::from_millis(50)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ));
        assert!(hub_lock(&hub.log).is_empty());
        drop(serial);
        done_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        worker.join().unwrap();
        assert_eq!(hub_lock(&hub.log).len(), 1);
    }

    #[test]
    fn session_switch_holds_the_state_lock_until_replay_finishes() {
        let ws = temp_workspace("hub-session-switch-lock");
        std::fs::create_dir_all(ws.join(".ui/sessions")).unwrap();
        let alpha = session_file(&ws, "alpha");
        let scenario = Json::obj(vec![
            ("model", Json::from("scripted")),
            ("steps", Json::Arr(vec![])),
        ]);
        let model = ui_core::ScriptedModel::from_json(&scenario).unwrap();
        let mut agent = Agent::new(
            ui_core::Journal::open(&alpha).unwrap(),
            Box::new(model),
            ws.clone(),
            ui_core::Limits::default(),
        );
        let mut hub = Hub::default();
        hub.workspace = ws;
        *hub.session.lock().unwrap() = "alpha".to_string();
        *hub.redaction_path.lock().unwrap() = Some(journal_state_key(&alpha));
        let hub = Arc::new(hub);
        let serial = hub_lock(&hub.redaction_lock);
        let (started_tx, started_rx) = channel();
        let (done_tx, done_rx) = channel();
        let threaded = hub.clone();
        let worker = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            let result = switch_agent_to_task_session(&mut agent, &threaded, "beta");
            done_tx.send(result).unwrap();
        });
        started_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert!(matches!(
            done_rx.recv_timeout(std::time::Duration::from_millis(50)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ));
        assert_eq!(hub_lock(&hub.session).as_str(), "alpha");
        drop(serial);
        let switched = done_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert!(switched);
        worker.join().unwrap();
        assert_eq!(hub_lock(&hub.session).as_str(), "beta");
    }

    #[test]
    fn skipped_audit_write_failure_is_returned_to_the_worker() {
        let ws = temp_workspace("queued-session-write-failure");
        std::fs::create_dir_all(ws.join(".ui/sessions")).unwrap();
        let alpha = session_file(&ws, "alpha");
        // 目标“日志文件”其实是目录：switch_journal 必须失败，且不能转写别的会话。
        std::fs::create_dir_all(session_file(&ws, "broken")).unwrap();
        let scenario = Json::obj(vec![
            ("model", Json::from("scripted")),
            ("steps", Json::Arr(vec![])),
        ]);
        let model = ui_core::ScriptedModel::from_json(&scenario).unwrap();
        let journal = ui_core::Journal::open(&alpha).unwrap();
        let mut agent = Agent::new(
            journal,
            Box::new(model),
            ws.clone(),
            ui_core::Limits::default(),
        );
        let mut hub = Hub::default();
        hub.workspace = ws.clone();
        *hub.session.lock().unwrap() = "alpha".to_string();
        let hub = Arc::new(hub);

        let err = append_skipped_audit(
            &mut agent,
            &hub,
            "cancelled-broken",
            "不能丢的账",
            "broken",
            "cancelled-while-queued",
        )
        .unwrap_err();
        assert!(err.contains("补记排队取消失败"), "{}", err);
        assert_eq!(agent.journal_path(), alpha.as_path());
        assert!(!std::fs::read_to_string(&alpha)
            .unwrap_or_default()
            .contains("不能丢的账"));
    }

    /// worker 认领任务与「本轮开始」之间不能有空窗：
    /// 那段时间里点停止，绝不能回答「没有东西可取消」然后让任务照跑。
    #[test]
    fn a_claimed_task_is_stoppable_before_the_turn_starts() {
        let hub = Hub::default();
        let first = hub.new_task("第一条".into());
        hub.enqueue(&first);
        let claimed = hub.take_queued().expect("队列里有任务");
        match hub.cancel_task(Some(&claimed.id)) {
            Cancelled::Active(id) => assert_eq!(id, "t1"),
            other => panic!("认领之后必须还能被点名停止，拿到 {:?}", other),
        }
        assert!(claimed.cancel.is_cancelled(), "令牌要真的落下");
        assert!(
            hub.take_skipped().is_empty(),
            "已经认领的不算「排队时被撤」，别记两笔"
        );
    }

    #[test]
    fn cancel_hits_running_first_and_never_leaks_to_the_next_task() {
        let hub = Hub::default();
        let running = hub.new_task("正在跑".into());
        let queued = hub.new_task("排队中".into());
        *hub.active.lock().unwrap() = Some(running.clone());
        hub.enqueue(&queued);
        // 不带 taskId：只停在正在跑的那一轮，排队的条子留着下一轮用
        match hub.cancel_task(None) {
            Cancelled::Active(id) => assert_eq!(id, "t1"),
            other => panic!("正在跑时必须回报 Active，拿到 {:?}", other),
        }
        assert!(running.cancel.is_cancelled());
        assert!(hub.active_cancelled(), "审批等待循环要能看见这次取消");
        assert!(!queued.cancel.is_cancelled(), "排队的没有被波及");
        match hub.cancel_task(Some("t404")) {
            Cancelled::Idle => {}
            other => panic!("点名不存在时不该说取消了谁，拿到 {:?}", other),
        }
        // 令牌跟着任务走：新任务是干净的，上一轮的「已取消」带不过来
        let next = hub.new_task("下一个".into());
        assert!(!next.cancel.is_cancelled());
        assert_eq!(next.id, "t3", "任务 ID 全局递增，页面才能贴住停的是哪条");
    }

    // ── 测试用的最小 HTTP 收发 ──（只处理一条连接，够验证路由与响应）
    fn temp_workspace(tag: &str) -> std::path::PathBuf {
        use std::sync::atomic::AtomicU64;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("ui-server-{}-{}-{}", tag, std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn hub_for(ws: &std::path::Path) -> Arc<Hub> {
        let mut hub = Hub::default();
        hub.workspace = ws.to_path_buf();
        let hub = Arc::new(hub);
        *hub.ready.lock().unwrap() = Some(Json::obj(vec![
            ("workspace", Json::from(ws.to_string_lossy().to_string())),
            ("model", Json::from("test")),
        ]));
        hub
    }

    /// 起一个只处理一条连接的“服务器”，把原始请求发过去，返回（响应头, 响应体）。
    fn http_request(hub: Arc<Hub>, raw: &str) -> (String, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (task_tx, task_rx) = channel::<WebTask>();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let _ = handle(stream, hub, task_tx);
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        client.write_all(raw.as_bytes()).unwrap();
        let mut out = Vec::new();
        let _ = client.read_to_end(&mut out);
        // 旧代码在超大 Content-Length 上会卡在 read_exact；先关客户端，让服务线程拿到 EOF 退出。
        drop(client);
        drop(task_rx);
        server.join().unwrap();
        let text = String::from_utf8_lossy(&out).to_string();
        match text.split_once("\r\n\r\n") {
            Some((head, body)) => (head.to_string(), body.to_string()),
            None => (text, String::new()),
        }
    }

    fn http_get(hub: Arc<Hub>, target: &str) -> (String, String) {
        http_request(
            hub,
            &format!(
                "GET {} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n",
                target
            ),
        )
    }

    fn http_post(hub: Arc<Hub>, path: &str, body: &str) -> (String, String) {
        http_request(
            hub,
            &format!(
                "POST {} HTTP/1.1\r\nHost: test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                path,
                body.len(),
                body
            ),
        )
    }

    #[test]
    fn web_revert_single_file_is_audited() {
        let ws = temp_workspace("api-revert");
        std::fs::write(ws.join("a.txt"), "old\n").unwrap();
        let cp = ui_core::checkpoint::create(&ws, "before").unwrap();
        let id = cp.str_at("id").unwrap().to_string();
        std::fs::write(ws.join("a.txt"), "new\n").unwrap();
        let hub = hub_for(&ws);
        let body = format!(
            "{{\"checkpoint\":\"{}\",\"path\":\"a.txt\",\"confirm\":true}}",
            id
        );
        let (head, out) = http_post(hub, "/api/revert", &body);
        assert!(head.contains("200 OK"), "{} {}", head, out);
        assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "old\n");
        let (events, corrupt) =
            ui_core::Journal::read(ws.join(".ui").join("journal.jsonl")).unwrap();
        assert!(corrupt.is_none());
        assert!(events
            .iter()
            .any(|e| e.str_at("kind") == Some("review/revert")));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn audit_export_is_verifiable_and_role_checked() {
        let ws = temp_workspace("audit-export");
        std::fs::create_dir_all(ws.join(".ui")).unwrap();
        let path = ws.join(".ui").join("journal.jsonl");
        let mut j = ui_core::Journal::open(&path).unwrap();
        j.append("note", Json::obj(vec![("text", Json::from("a"))]))
            .unwrap();
        j.append("note", Json::obj(vec![("text", Json::from("b"))]))
            .unwrap();
        drop(j);

        let hub = hub_for(&ws);
        let (head, body) = http_get(hub.clone(), "/api/audit/export?since=2&limit=1");
        assert!(head.contains("200 OK"), "{}", head);
        let out = ui_core::json::parse(body.trim()).unwrap();
        assert_eq!(out.u64_at("total"), Some(2));
        assert_eq!(out.u64_at("count"), Some(1));
        assert_eq!(out.str_at("sha256").map(str::len), Some(64));

        let trusted = trusted_hub(&ws, "export-secret");
        let viewer = http_request(
            trusted,
            "GET /api/audit/export HTTP/1.1\r\nHost: test\r\nX-UI-Proxy-Secret: export-secret\r\nX-UI-User: v@example.com\r\nX-UI-Roles: viewer\r\nConnection: close\r\n\r\n",
        );
        assert!(viewer.0.contains("403"), "{}", viewer.0);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn audit_export_hmac_is_stable_and_optional() {
        let ws = temp_workspace("audit-hmac");
        std::fs::create_dir_all(ws.join(".ui")).unwrap();
        let path = ws.join(".ui").join("journal.jsonl");
        let mut j = ui_core::Journal::open(&path).unwrap();
        j.append("note", Json::obj(vec![("text", Json::from("a"))]))
            .unwrap();
        drop(j);

        let mut h = Hub::default();
        h.workspace = ws.clone();
        let unsigned = audit_export(&Arc::new(h), None, None).unwrap();
        assert!(matches!(unsigned.get("hmac"), Some(Json::Null)));

        let mut h = Hub::default();
        h.workspace = ws.clone();
        h.audit_hmac_key = Some("test-key".into());
        h.audit_key_id = Some("k1".into());
        let hub = Arc::new(h);
        let a = audit_export(&hub, None, None).unwrap();
        let b = audit_export(&hub, None, None).unwrap();
        let hmac = a.str_at("hmac").unwrap_or("");
        assert_eq!(hmac.len(), 64);
        assert_eq!(Some(hmac), b.str_at("hmac"), "同一批事件签名必须稳定");
        assert_eq!(a.str_at("keyId"), Some("k1"));
        assert_eq!(a.str_at("hmacAlg"), Some("HMAC-SHA256"));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn admin_manage_cannot_grant_owner() {
        let ws = temp_workspace("rbac-owner-grant");
        let secret = "rbac-owner-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        let body = r#"{"id":"alice@example.com","role":"owner"}"#;

        let (head, _) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/users",
            body,
            secret,
            "admin@example.com",
            "admin",
        );
        assert!(head.contains("403"), "manage 不能授予 owner: {}", head);

        let (head, out) = proxy_call(
            hub,
            "PUT",
            "/api/admin/users",
            body,
            secret,
            "owner@example.com",
            "owner",
        );
        assert!(
            head.contains("200"),
            "owner 应能授予 owner: {} {}",
            head,
            out
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn admin_page_is_served() {
        let ws = temp_workspace("admin-page");
        let hub = hub_for(&ws);
        let (head, body) = http_get(hub, "/admin");
        assert!(head.contains("200 OK"), "{}", head);
        assert!(body.contains("管理面"), "admin page missing title");
        assert!(
            body.contains("/api/audit/export"),
            "admin page missing audit link"
        );
        assert!(
            body.contains("/api/admin/rbac"),
            "admin page missing RBAC table"
        );
        assert!(
            body.contains("id=\"roleMatrix\"") && body.contains("id=\"matrixSave\""),
            "admin page missing writable role matrix form"
        );
        assert!(
            body.contains("id=\"userForm\"") && body.contains("id=\"userBody\""),
            "admin page missing user add/edit/delete form"
        );
        assert!(
            body.contains("/api/admin/users"),
            "admin page must talk to the users API"
        );
        assert!(
            !body.contains("http://") && !body.contains("https://"),
            "管理面不能引用外部 CDN"
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn metrics_endpoint_exposes_gauges() {
        let ws = temp_workspace("metrics");
        let hub = hub_for(&ws);
        hub.push(Json::obj(vec![("type", Json::from("note"))]));
        let (head, body) = http_get(hub, "/api/metrics");
        assert!(head.contains("200 OK"), "{}", head);
        assert!(head.contains("text/plain"), "{}", head);
        assert!(body.contains("ui_up 1"), "{}", body);
        assert!(body.contains("ui_events_seq 1"), "{}", body);
        assert!(body.contains("ui_events_in_memory 1"), "{}", body);
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 受信代理模式的测试 hub：loopback + 共享密钥都配齐。
    ///
    /// 同时按生产启动顺序加载 rbac.json / users.json：测试要么显式覆盖，
    /// 要么拿到与 `ui serve` 完全一样的初始状态（含损坏时的 Invalid）。
    fn trusted_hub(ws: &std::path::Path, secret: &str) -> Arc<Hub> {
        let mut hub = Hub::default();
        hub.workspace = ws.to_path_buf();
        hub.trusted_proxy = Some("loopback".into());
        hub.trusted_proxy_secret = Some(secret.to_string());
        let rbac_cfg = load_rbac(ws);
        let users_cfg = match &rbac_cfg {
            RbacConfig::Valid(rbac) => load_users(ws, rbac),
            RbacConfig::Invalid(_) => UsersConfig::Valid(UsersStore::default()),
        };
        hub.rbac = Mutex::new(rbac_cfg);
        hub.users = Mutex::new(users_cfg);
        Arc::new(hub)
    }

    fn write_raw_users(ws: &std::path::Path, text: &str) {
        std::fs::create_dir_all(ws.join(".ui")).unwrap();
        std::fs::write(ws.join(".ui").join("users.json"), text).unwrap();
    }

    fn load_users_from_disk(ws: &std::path::Path) -> UsersConfig {
        match load_rbac(ws) {
            RbacConfig::Valid(rbac) => load_users(ws, &rbac),
            RbacConfig::Invalid(e) => UsersConfig::Invalid(e),
        }
    }

    fn write_rbac_config(ws: &std::path::Path, rbac: &Rbac) {
        std::fs::create_dir_all(ws.join(".ui")).unwrap();
        std::fs::write(
            ws.join(".ui").join("rbac.json"),
            rbac.to_json().to_pretty() + "\n",
        )
        .unwrap();
    }

    /// 带受信代理密钥与身份头的请求。
    fn proxy_call(
        hub: Arc<Hub>,
        method: &str,
        path: &str,
        body: &str,
        secret: &str,
        user: &str,
        roles: &str,
    ) -> (String, String) {
        http_request(
            hub,
            &format!(
                "{} {} HTTP/1.1\r\nHost: test\r\nContent-Type: application/json\r\nX-UI-Proxy-Secret: {}\r\nX-UI-User: {}\r\nX-UI-Roles: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                method,
                path,
                secret,
                user,
                roles,
                body.len(),
                body
            ),
        )
    }

    #[test]
    fn viewer_cannot_read_admin_rbac_but_auditor_can() {
        let ws = temp_workspace("rbac-read");
        let secret = "rbac-read-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);

        let (head, _) = proxy_call(
            hub.clone(),
            "GET",
            "/api/admin/rbac",
            "",
            secret,
            "v@example.com",
            "viewer",
        );
        assert!(head.contains("403"), "viewer 读 RBAC 必须 403: {}", head);

        let (head, body) = proxy_call(
            hub.clone(),
            "GET",
            "/api/admin/rbac",
            "",
            secret,
            "a@example.com",
            "auditor",
        );
        assert!(
            head.contains("200"),
            "auditor 应能读 RBAC: {} {}",
            head,
            body
        );
        let parsed = json::parse(body.trim()).unwrap();
        let roles = parsed.get("roles").expect("roles");
        assert_eq!(
            roles
                .bool_at("owner")
                .or_else(|| roles.get("owner").and_then(|r| r.bool_at("manage"))),
            Some(true),
            "应返回角色矩阵: {}",
            body
        );
        assert!(parsed.get("users").is_some(), "应返回用户映射: {}", body);

        // 没有身份头像 /api/admin/* 一样 401，而不是把空 actor 当 viewer。
        let (head, _) = http_request(
            hub.clone(),
            &format!(
                "GET /api/admin/rbac HTTP/1.1\r\nHost: test\r\nX-UI-Proxy-Secret: {}\r\nConnection: close\r\n\r\n",
                secret
            ),
        );
        assert!(head.contains("401"), "无 actor 必须 401: {}", head);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn operator_cannot_change_roles_but_owner_can_and_audit_lands() {
        let ws = temp_workspace("rbac-role-update");
        let secret = "rbac-role-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        let body = r#"{"name":"operator","write":false,"audit":false,"manage":false}"#;

        let (head, _) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/roles",
            body,
            secret,
            "o@example.com",
            "operator",
        );
        assert!(head.contains("403"), "operator 改角色必须 403: {}", head);
        assert!(
            !ws.join(".ui").join("rbac.json").exists(),
            "403 不能留下任何落盘副作用"
        );

        let (head, out) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/roles",
            body,
            secret,
            "owner@example.com",
            "owner",
        );
        assert!(head.contains("200"), "owner 应能改角色: {} {}", head, out);
        let saved = std::fs::read_to_string(ws.join(".ui").join("rbac.json")).unwrap();
        let parsed = json::parse(saved.trim()).unwrap();
        assert_eq!(
            parsed
                .get("roles")
                .and_then(|r| r.get("operator"))
                .and_then(|r| r.bool_at("write")),
            Some(false),
            "新矩阵必须原子落盘: {}",
            saved
        );

        let (events, corrupt) =
            ui_core::Journal::read(ws.join(".ui").join("journal.jsonl")).unwrap();
        assert!(corrupt.is_none(), "审计日志不该损坏");
        assert!(
            events.iter().any(|e| {
                e.str_at("kind") == Some("rbac/role-update")
                    && e.str_at("actor") == Some("owner@example.com")
            }),
            "角色更新必须写审计事件"
        );

        // 权限立即生效：同一 operator 现在没有 write，连 /api/say 都 403。
        let (head, _) = proxy_call(
            hub,
            "POST",
            "/api/say",
            "{\"text\":\"hi\"}",
            secret,
            "o@example.com",
            "operator",
        );
        assert!(head.contains("403"), "矩阵更新后 operator 不能写: {}", head);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn rbac_user_mapping_overrides_header_roles() {
        let ws = temp_workspace("rbac-user-map");
        let secret = "rbac-map-secret";
        let mut rbac = Rbac::default_matrix();
        rbac.users
            .insert("alice@example.com".into(), "operator".into());
        rbac.users.insert("bob@example.com".into(), "viewer".into());
        write_rbac_config(&ws, &rbac);

        let hub = trusted_hub(&ws, secret);
        *hub.rbac.lock().unwrap() = load_rbac(&ws);

        // 代理给的是 viewer，配置把 alice 映射为 operator：映射覆盖头里的角色。
        let (head, out) = proxy_call(
            hub.clone(),
            "POST",
            "/api/say",
            "{\"text\":\"hi\"}",
            secret,
            "alice@example.com",
            "viewer",
        );
        assert!(
            head.contains("200"),
            "用户映射应抬到 operator: {} {}",
            head,
            out
        );

        // 反向也必须成立：头里写 owner，映射为 viewer 就只能读，管理面 403。
        let (head, _) = proxy_call(
            hub.clone(),
            "GET",
            "/api/admin/rbac",
            "",
            secret,
            "bob@example.com",
            "owner",
        );
        assert!(head.contains("403"), "用户映射必须能降权: {}", head);

        // 未映射用户仍按头里的 viewer：不能写。
        let (head, _) = proxy_call(
            hub,
            "POST",
            "/api/say",
            "{\"text\":\"hi\"}",
            secret,
            "eve@example.com",
            "viewer",
        );
        assert!(head.contains("403"), "未映射用户按原角色判定: {}", head);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn corrupt_rbac_json_fails_closed() {
        let ws = temp_workspace("rbac-corrupt");
        std::fs::create_dir_all(ws.join(".ui")).unwrap();
        std::fs::write(ws.join(".ui").join("rbac.json"), "{ not-json").unwrap();
        assert!(
            matches!(load_rbac(&ws), RbacConfig::Invalid(_)),
            "损坏的 rbac.json 必须解析失败，不能静默回退默认矩阵"
        );

        let hub = trusted_hub(&ws, "rbac-corrupt-secret");
        *hub.rbac.lock().unwrap() = load_rbac(&ws);
        let (head, _) = proxy_call(
            hub.clone(),
            "GET",
            "/api/admin/rbac",
            "",
            "rbac-corrupt-secret",
            "owner@example.com",
            "owner",
        );
        assert!(
            head.contains("503"),
            "损坏后读 RBAC 必须 fail closed: {}",
            head
        );
        let (head, _) = proxy_call(
            hub,
            "PUT",
            "/api/admin/roles",
            r#"{"name":"operator","write":true,"audit":false,"manage":false}"#,
            "rbac-corrupt-secret",
            "owner@example.com",
            "owner",
        );
        assert!(
            head.contains("503"),
            "损坏后写 RBAC 必须 fail closed: {}",
            head
        );

        // 结构合法但字段类型错误，同样拒绝。
        std::fs::write(
            ws.join(".ui").join("rbac.json"),
            r#"{"roles":{"operator":{"write":"yes","audit":false,"manage":false}}}"#,
        )
        .unwrap();
        assert!(matches!(load_rbac(&ws), RbacConfig::Invalid(_)));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn rbac_role_update_validates_names_and_booleans() {
        let ws = temp_workspace("rbac-validate");
        let secret = "rbac-validate-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        for body in [
            r#"{"name":"bad name","write":true,"audit":false,"manage":false}"#,
            r#"{"name":"operator","write":true}"#,
            r#"{"roles":{"operator":{"write":true,"audit":"no","manage":false}}}"#,
            r#"{"roles":{"operator":{"write":true,"audit":false,"manage":false,"typo":true}}}"#,
        ] {
            let (head, out) = proxy_call(
                hub.clone(),
                "PUT",
                "/api/admin/roles",
                body,
                secret,
                "owner@example.com",
                "owner",
            );
            assert!(head.contains("400"), "非法角色定义应 400: {} {}", head, out);
        }
        let (head, out) = proxy_call(
            hub,
            "PUT",
            "/api/admin/users",
            r#"{"id":"x@example.com","role":"no-such-role"}"#,
            secret,
            "owner@example.com",
            "owner",
        );
        assert!(head.contains("400"), "未知角色应 400: {} {}", head, out);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn rbac_api_never_writes_proxy_secret() {
        let ws = temp_workspace("rbac-secret");
        let secret = "not-a-real-rbac-credential"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);

        let (head, body) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/users",
            r#"{"id":"alice@example.com","role":"operator"}"#,
            secret,
            "owner@example.com",
            "owner",
        );
        assert!(head.contains("200"), "{} {}", head, body);
        assert!(!body.contains(secret), "响应里不得出现代理密钥");

        let (head, body) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/roles",
            r#"{"name":"custom","write":true,"audit":false,"manage":false}"#,
            secret,
            "owner@example.com",
            "owner",
        );
        assert!(head.contains("200"), "{} {}", head, body);

        let (head, body) = proxy_call(
            hub.clone(),
            "DELETE",
            "/api/admin/users?id=alice%40example.com",
            "",
            secret,
            "owner@example.com",
            "owner",
        );
        assert!(head.contains("200"), "{} {}", head, body);
        assert!(!body.contains(secret), "响应里不得出现代理密钥");

        let rbac_text = std::fs::read_to_string(ws.join(".ui").join("rbac.json")).unwrap();
        assert!(!rbac_text.contains(secret), "rbac.json 不得写进代理密钥");
        let journal_text =
            std::fs::read_to_string(ws.join(".ui").join("journal.jsonl")).unwrap_or_default();
        assert!(
            journal_text.contains("rbac/user-update") && journal_text.contains("rbac/role-update"),
            "两类变更都要落审计"
        );
        assert!(!journal_text.contains(secret), "journal 不得写进代理密钥");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn rbac_audit_goes_to_the_current_session_journal() {
        let ws = temp_workspace("rbac-session");
        let secret = "rbac-session-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        *hub.session.lock().unwrap() = "ops".to_string();

        let (head, out) = proxy_call(
            hub,
            "PUT",
            "/api/admin/users",
            r#"{"id":"alice@example.com","role":"operator"}"#,
            secret,
            "owner@example.com",
            "owner",
        );
        assert!(head.contains("200"), "{} {}", head, out);
        let session_journal = ws.join(".ui").join("sessions").join("ops.jsonl");
        assert!(session_journal.exists(), "审计必须写当前 session journal");
        let text = std::fs::read_to_string(&session_journal).unwrap();
        assert!(text.contains("rbac/user-update"), "{}", text);
        assert!(
            !ws.join(".ui").join("journal.jsonl").exists(),
            "不能误写到 default session"
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// `.ui/users.json` 是用户表的唯一事实：它覆盖头里的角色，并把停用账号
    /// 挡在所有请求之外（不是降成 viewer，而是 403）。
    #[test]
    fn users_json_overrides_roles_and_disabled_is_403() {
        let ws = temp_workspace("users-store");
        let secret = "users-store-secret"; // allowlist secret: 测试用假值
        write_raw_users(
            &ws,
            r#"{
  "users": [
    {"id": "alice@example.com", "role": "operator", "disabled": false, "display": "Alice"},
    {"id": "bob@example.com", "role": "viewer", "disabled": true}
  ]
}"#,
        );
        let hub = trusted_hub(&ws, secret);

        // 头里写 viewer，users.json 映射为 operator：映射赢。
        let (head, out) = proxy_call(
            hub.clone(),
            "POST",
            "/api/say",
            "{\"text\":\"hi\"}",
            secret,
            "alice@example.com",
            "viewer",
        );
        assert!(
            head.contains("200"),
            "users.json 应抬到 operator: {} {}",
            head,
            out
        );

        // bob 在 users.json 里 disabled：头里写 owner 也只能拿到 403。
        for path in [
            "/api/state",
            "/api/admin/rbac",
            "/api/admin/users",
            "/admin",
        ] {
            let (head, body) = proxy_call(
                hub.clone(),
                "GET",
                path,
                "",
                secret,
                "bob@example.com",
                "owner",
            );
            assert!(
                head.contains("403"),
                "disabled 用户访问 {} 必须 403: {} {}",
                path,
                head,
                body
            );
            assert!(body.contains("禁用"), "403 文案应说明禁用: {}", body);
        }

        // 停用影响的是账号，不是全局：alice 仍可读管理面（operator 不行）。
        let (head, _) = proxy_call(
            hub,
            "GET",
            "/api/state",
            "",
            secret,
            "alice@example.com",
            "owner",
        );
        assert!(head.contains("200"), "未停用用户不受影响: {}", head);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn corrupt_users_json_fails_closed() {
        let ws = temp_workspace("users-corrupt");
        let secret = "users-corrupt-secret"; // allowlist secret: 测试用假值
        write_raw_users(&ws, "{ not-json");
        assert!(
            matches!(load_users_from_disk(&ws), UsersConfig::Invalid(_)),
            "损坏的 users.json 必须解析失败"
        );
        let hub = trusted_hub(&ws, secret);
        for (method, body) in [
            ("GET", ""),
            ("PUT", r#"{"id":"alice@example.com","role":"operator"}"#),
        ] {
            let (head, out) = proxy_call(
                hub.clone(),
                method,
                "/api/admin/users",
                body,
                secret,
                "owner@example.com",
                "owner",
            );
            assert!(
                head.contains("503"),
                "{} 必须 fail closed: {} {}",
                method,
                head,
                out
            );
        }

        // 结构错误（未知角色 / 非布尔 disabled / 未知字段）同样 fail closed。
        for bad in [
            r#"{"users":[{"id":"a@example.com","role":"no-such-role"}]}"#,
            r#"{"users":[{"id":"a@example.com","role":"viewer","disabled":"yes"}]}"#,
            r#"{"users":[{"id":"a@example.com","role":"viewer","typo":1}]}"#,
            r#"{"users":[],"extra":1}"#,
            r#"{"users":[{"id":"a@example.com","role":"viewer"},{"id":"a@example.com","role":"admin"}]}"#,
        ] {
            std::fs::write(ws.join(".ui").join("users.json"), bad).unwrap();
            assert!(
                matches!(load_users_from_disk(&ws), UsersConfig::Invalid(_)),
                "应拒绝: {}",
                bad
            );
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn admin_users_api_requires_audit_to_read_and_manage_to_write() {
        let ws = temp_workspace("users-perms");
        let secret = "users-perms-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);

        // 本地单用户模式（没有 actor）一样 401。
        let (head, _) = http_get(hub.clone(), "/api/admin/users");
        assert!(head.contains("401"), "无 actor 必须 401: {}", head);

        let (head, _) = proxy_call(
            hub.clone(),
            "GET",
            "/api/admin/users",
            "",
            secret,
            "v@example.com",
            "viewer",
        );
        assert!(head.contains("403"), "viewer 不能读用户表: {}", head);

        let (head, body) = proxy_call(
            hub.clone(),
            "GET",
            "/api/admin/users",
            "",
            secret,
            "a@example.com",
            "auditor",
        );
        assert!(
            head.contains("200"),
            "auditor 应能读用户表: {} {}",
            head,
            body
        );
        let parsed = json::parse(body.trim()).unwrap();
        assert_eq!(parsed.str_at("source"), Some(".ui/rbac.json#users"));
        assert!(parsed.arr_at("users").is_some());
        assert!(parsed.arr_at("roles").is_some());

        let (head, _) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/users",
            r#"{"id":"alice@example.com","role":"operator"}"#,
            secret,
            "a@example.com",
            "auditor",
        );
        assert!(head.contains("403"), "auditor 不能写用户表: {}", head);

        let (head, body) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/users",
            r#"{"id":"alice@example.com","role":"operator","display":"Alice","disabled":false}"#,
            secret,
            "admin@example.com",
            "admin",
        );
        assert!(
            head.contains("200"),
            "admin 应能写用户表: {} {}",
            head,
            body
        );
        let parsed = json::parse(body.trim()).unwrap();
        assert!(
            parsed.u64_at("journalSeq").is_some(),
            "响应应带 journalSeq: {}",
            body
        );
        assert!(
            ws.join(".ui").join("users.json").exists(),
            "变更必须落 users.json"
        );

        // /api/state 的 perms 让页面不用自己猜权限。
        let (_, state) = proxy_call(
            hub,
            "GET",
            "/api/state",
            "",
            secret,
            "admin@example.com",
            "admin",
        );
        let state = json::parse(state.trim()).unwrap();
        let perms = state.get("perms").expect("perms");
        assert_eq!(perms.bool_at("manage"), Some(true));
        assert_eq!(perms.bool_at("owner"), Some(false));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn only_owner_can_grant_or_revoke_owner() {
        let ws = temp_workspace("users-owner");
        let secret = "users-owner-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);

        // admin 有 manage，但没有 owner：不能授予 owner。
        let (head, body) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/users",
            r#"{"id":"alice@example.com","role":"owner"}"#,
            secret,
            "admin@example.com",
            "admin",
        );
        assert!(
            head.contains("403"),
            "admin 不能授予 owner: {} {}",
            head,
            body
        );

        // manage 管普通用户没问题。
        let (head, body) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/users",
            r#"{"id":"bob@example.com","role":"operator"}"#,
            secret,
            "admin@example.com",
            "admin",
        );
        assert!(
            head.contains("200"),
            "admin 应能管普通用户: {} {}",
            head,
            body
        );

        // owner 亲自授予之后，admin 也不能改 / 删 / 停用这条 owner 记录。
        let (head, body) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/users",
            r#"{"id":"alice@example.com","role":"owner"}"#,
            secret,
            "root@example.com",
            "owner",
        );
        assert!(
            head.contains("200"),
            "owner 应能授予 owner: {} {}",
            head,
            body
        );
        for body_json in [
            r#"{"id":"alice@example.com","role":"operator"}"#,
            r#"{"id":"alice@example.com","disabled":true}"#,
        ] {
            let (head, out) = proxy_call(
                hub.clone(),
                "PUT",
                "/api/admin/users",
                body_json,
                secret,
                "admin@example.com",
                "admin",
            );
            assert!(
                head.contains("403"),
                "admin 不能改 owner: {} {} {}",
                head,
                body_json,
                out
            );
        }
        let (head, out) = proxy_call(
            hub.clone(),
            "DELETE",
            "/api/admin/users?id=alice%40example.com",
            "",
            secret,
            "admin@example.com",
            "admin",
        );
        assert!(head.contains("403"), "admin 不能删 owner: {} {}", head, out);

        // owner 本人可以撤，管理员不能最后把 owner 撤空（矩阵层另有约束）。
        let (head, out) = proxy_call(
            hub,
            "DELETE",
            "/api/admin/users?id=alice%40example.com",
            "",
            secret,
            "root@example.com",
            "owner",
        );
        assert!(
            head.contains("200"),
            "owner 应能删除 owner: {} {}",
            head,
            out
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn users_json_migrates_legacy_mapping_and_audits_changes() {
        let ws = temp_workspace("users-migrate");
        let secret = "users-migrate-secret"; // allowlist secret: 测试用假值
        let mut rbac = Rbac::default_matrix();
        rbac.users
            .insert("alice@example.com".into(), "operator".into());
        write_rbac_config(&ws, &rbac);
        let hub = trusted_hub(&ws, secret);

        // 第一次写：旧映射整体迁进 users.json，并带上 display/disabled。
        let (head, body) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/users",
            r#"{"id":"alice@example.com","display":"Alice","disabled":true}"#,
            secret,
            "admin@example.com",
            "admin",
        );
        assert!(head.contains("200"), "{} {}", head, body);
        let text = std::fs::read_to_string(ws.join(".ui").join("users.json")).unwrap();
        let file = json::parse(text.trim()).unwrap();
        let rows = file.arr_at("users").expect("users 数组");
        assert_eq!(rows.len(), 1, "{}", text);
        assert_eq!(rows[0].str_at("id"), Some("alice@example.com"));
        assert_eq!(rows[0].str_at("role"), Some("operator"));
        assert_eq!(rows[0].bool_at("disabled"), Some(true));
        assert_eq!(rows[0].str_at("display"), Some("Alice"));
        assert!(
            file.get("users").is_some() && file.get("roles").is_none(),
            "users.json 只存用户表: {}",
            text
        );

        // 审计：action=disable，且不写代理密钥。
        let journal = std::fs::read_to_string(ws.join(".ui").join("journal.jsonl")).unwrap();
        assert!(journal.contains("rbac/user-update"), "{}", journal);
        assert!(journal.contains("\"action\":\"disable\""), "{}", journal);
        assert!(!journal.contains(secret), "journal 不得写进代理密钥");

        // 重新加载必须得到同一份表（重启不会回退）。
        let reloaded = load_users_from_disk(&ws);
        match reloaded {
            UsersConfig::Valid(store) => {
                assert_eq!(store.source, UsersSource::File);
                let alice = store.users.get("alice@example.com").expect("alice");
                assert_eq!(alice.role, "operator");
                assert!(alice.disabled);
                assert_eq!(alice.display.as_deref(), Some("Alice"));
            }
            UsersConfig::Invalid(e) => panic!("users.json 应可重新加载: {}", e),
        }

        // 删除：文件里留下空数组，而不是把文件删掉（空表 ≠ 回退旧映射）。
        let (head, body) = proxy_call(
            hub,
            "DELETE",
            "/api/admin/users?id=alice%40example.com",
            "",
            secret,
            "admin@example.com",
            "admin",
        );
        assert!(head.contains("200"), "{} {}", head, body);
        let text = std::fs::read_to_string(ws.join(".ui").join("users.json")).unwrap();
        let file = json::parse(text.trim()).unwrap();
        assert_eq!(file.arr_at("users").map(|r| r.len()), Some(0), "{}", text);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn role_matrix_cannot_drop_role_referenced_by_users_json() {
        let ws = temp_workspace("users-role-ref");
        let secret = "users-role-ref-secret"; // allowlist secret: 测试用假值
        write_raw_users(
            &ws,
            r#"{"users":[{"id":"alice@example.com","role":"operator"}]}"#,
        );
        let hub = trusted_hub(&ws, secret);

        let (head, body) = proxy_call(
            hub,
            "PUT",
            "/api/admin/roles",
            r#"{"roles":{"viewer":{"write":false,"audit":false,"manage":false},
                         "auditor":{"write":false,"audit":true,"manage":false},
                         "admin":{"write":true,"audit":true,"manage":true},
                         "owner":{"write":true,"audit":true,"manage":true}}}"#,
            secret,
            "root@example.com",
            "owner",
        );
        assert!(
            head.contains("400") && body.contains("operator"),
            "删掉被用户引用的角色必须 400: {} {}",
            head,
            body
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn concurrent_role_updates_do_not_lose_writes() {
        let ws = temp_workspace("admin-concurrent-roles");
        let secret = "admin-concurrent-roles-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        const N: usize = 8;
        let barrier = Arc::new(std::sync::Barrier::new(N));
        let mut workers = Vec::new();
        for i in 0..N {
            let hub = hub.clone();
            let barrier = barrier.clone();
            let secret = secret.to_string();
            workers.push(std::thread::spawn(move || {
                // 同时起跑：旧实现会各自读到同一份旧矩阵，最后一个整表保存者
                // 把其余更新覆盖掉。管理写锁必须让它们串行提交。
                barrier.wait();
                let body = format!(
                    r#"{{"name":"role{}","write":true,"audit":false,"manage":false}}"#,
                    i
                );
                proxy_call(
                    hub,
                    "PUT",
                    "/api/admin/roles",
                    &body,
                    &secret,
                    "root@example.com",
                    "owner",
                )
            }));
        }
        for worker in workers {
            let (head, out) = worker.join().unwrap();
            assert!(head.contains("200"), "并发角色更新失败: {} {}", head, out);
        }

        let saved = std::fs::read_to_string(ws.join(".ui").join("rbac.json")).unwrap();
        let parsed = json::parse(saved.trim()).unwrap();
        let roles = parsed.get("roles").expect("roles");
        for i in 0..N {
            assert!(
                roles.get(&format!("role{}", i)).is_some(),
                "并发更新丢了 role{}: {}",
                i,
                saved
            );
        }
        assert_eq!(
            roles.get("owner").and_then(|owner| owner.bool_at("manage")),
            Some(true),
            "串行提交也不能破坏 owner: {}",
            saved
        );

        let (events, corrupt) =
            ui_core::Journal::read(ws.join(".ui").join("journal.jsonl")).unwrap();
        assert!(corrupt.is_none(), "审计日志不该损坏");
        let intents = events
            .iter()
            .filter(|e| e.str_at("kind") == Some("rbac/role-update-intent"))
            .count();
        let finals = events
            .iter()
            .filter(|e| e.str_at("kind") == Some("rbac/role-update"))
            .count();
        assert_eq!(intents, N, "每次角色更新都要先写 intent");
        assert_eq!(finals, N, "每次角色更新都要写最终审计");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn concurrent_user_updates_do_not_lose_writes() {
        let ws = temp_workspace("admin-concurrent-users");
        let secret = "admin-concurrent-users-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        const N: usize = 8;
        let barrier = Arc::new(std::sync::Barrier::new(N));
        let mut workers = Vec::new();
        for i in 0..N {
            let hub = hub.clone();
            let barrier = barrier.clone();
            let secret = secret.to_string();
            workers.push(std::thread::spawn(move || {
                barrier.wait();
                let body = format!(r#"{{"id":"u{}@example.com","role":"operator"}}"#, i);
                proxy_call(
                    hub,
                    "PUT",
                    "/api/admin/users",
                    &body,
                    &secret,
                    "admin@example.com",
                    "admin",
                )
            }));
        }
        for worker in workers {
            let (head, out) = worker.join().unwrap();
            assert!(head.contains("200"), "并发用户更新失败: {} {}", head, out);
        }

        let saved = std::fs::read_to_string(ws.join(".ui").join("users.json")).unwrap();
        let parsed = json::parse(saved.trim()).unwrap();
        let rows = parsed.arr_at("users").expect("users 数组");
        assert_eq!(rows.len(), N, "并发更新丢了用户: {}", saved);
        for i in 0..N {
            let id = format!("u{}@example.com", i);
            assert!(
                rows.iter().any(|row| row.str_at("id") == Some(id.as_str())),
                "并发更新丢了 {}: {}",
                id,
                saved
            );
        }

        let (events, corrupt) =
            ui_core::Journal::read(ws.join(".ui").join("journal.jsonl")).unwrap();
        assert!(corrupt.is_none(), "审计日志不该损坏");
        let intents = events
            .iter()
            .filter(|e| e.str_at("kind") == Some("rbac/user-update-intent"))
            .count();
        let finals = events
            .iter()
            .filter(|e| e.str_at("kind") == Some("rbac/user-update"))
            .count();
        assert_eq!(intents, N, "每次用户更新都要先写 intent");
        assert_eq!(finals, N, "每次用户更新都要写最终审计");
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 直接证明管理面写路由会取专用写锁：锁被占住时请求不能完成，
    /// 释放后按正常流程落账。并发用例证明“不丢更新”，这条证明“确实串行”。
    #[test]
    fn admin_write_route_waits_for_the_serialization_lock() {
        let ws = temp_workspace("admin-lock-wait");
        let secret = "admin-lock-wait-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        let guard = hub_lock(&hub.admin_write);
        let (tx, rx) = channel();
        let hub2 = hub.clone();
        let secret2 = secret.to_string();
        let worker = std::thread::spawn(move || {
            let result = proxy_call(
                hub2,
                "PUT",
                "/api/admin/roles",
                r#"{"name":"locked","write":true,"audit":false,"manage":false}"#,
                &secret2,
                "root@example.com",
                "owner",
            );
            let _ = tx.send(result);
        });
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(300))
                .is_err(),
            "管理写锁被占用时，写请求不能提前完成"
        );
        drop(guard);
        let (head, out) = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("释放管理写锁后请求应完成");
        assert!(head.contains("200"), "{} {}", head, out);
        worker.join().unwrap();
        let saved = std::fs::read_to_string(ws.join(".ui").join("rbac.json")).unwrap();
        assert!(
            saved.contains("\"locked\""),
            "释放锁后更新应落盘: {}",
            saved
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// TOCTOU：入口预检通过 → 等管理写锁 → 持锁期间被降权 → 锁内必须重判。
    ///
    /// 这里模拟“另一个管理员已经提交”的降权：把 `admin` 角色的 `manage`
    /// 改掉（真实路径也会同时落盘）。若实现只信入口快照，请求会 200 并把
    /// 用户写进 `users.json`；锁内二次鉴权必须让它在落盘前 403。
    #[test]
    fn admin_user_write_rechecks_manage_after_waiting_for_the_lock() {
        let ws = temp_workspace("admin-recheck-manage");
        let secret = "admin-recheck-manage-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        let guard = hub_lock(&hub.admin_write);
        let (tx, rx) = channel();
        let hub2 = hub.clone();
        let secret2 = secret.to_string();
        let worker = std::thread::spawn(move || {
            let result = proxy_call(
                hub2,
                "PUT",
                "/api/admin/users",
                r#"{"id":"alice@example.com","role":"operator"}"#,
                &secret2,
                "admin@example.com",
                "admin",
            );
            let _ = tx.send(result);
        });
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(300))
                .is_err(),
            "持锁期间写请求不能完成"
        );
        // 模拟等锁期间另一个管理写已提交：admin 不再有 manage。
        {
            let mut cfg = hub_lock(&hub.rbac);
            match &mut *cfg {
                RbacConfig::Valid(rbac) => {
                    rbac.roles.get_mut("admin").expect("admin 角色").manage = false;
                }
                RbacConfig::Invalid(e) => panic!("测试 hub 不该是 Invalid: {}", e),
            }
        }
        drop(guard);
        let (head, body) = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("释放管理写锁后请求应完成");
        worker.join().unwrap();
        assert!(
            head.contains("403"),
            "降权后写请求必须 403: {} {}",
            head,
            body
        );
        assert!(
            body.contains("等待管理写锁"),
            "必须是锁内二次鉴权拦下（而不是入口预检）: {}",
            body
        );
        assert!(
            !ws.join(".ui").join("users.json").exists(),
            "鉴权失败不能落盘用户表"
        );
        let journal = ws.join(".ui").join("journal.jsonl");
        if journal.exists() {
            let (events, _) = ui_core::Journal::read(&journal).unwrap();
            assert!(
                !events
                    .iter()
                    .any(|e| e.str_at("kind") == Some("rbac/user-update-intent")),
                "鉴权失败不能先写 intent"
            );
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 同上，但降权来自**用户映射**：入口时头里的 owner 还有效，等锁期间
    /// 另一个管理员把该 actor 映射成 admin（`manage` 有、`owner` 没有）。
    #[test]
    fn admin_role_write_rechecks_owner_after_waiting_for_the_lock() {
        let ws = temp_workspace("admin-recheck-owner");
        let secret = "admin-recheck-owner-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        let guard = hub_lock(&hub.admin_write);
        let (tx, rx) = channel();
        let hub2 = hub.clone();
        let secret2 = secret.to_string();
        let worker = std::thread::spawn(move || {
            let result = proxy_call(
                hub2,
                "PUT",
                "/api/admin/roles",
                r#"{"name":"locked","write":true,"audit":false,"manage":false}"#,
                &secret2,
                "root@example.com",
                "owner",
            );
            let _ = tx.send(result);
        });
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(300))
                .is_err(),
            "持锁期间写请求不能完成"
        );
        // 模拟等锁期间另一个管理写已提交：root 被用户映射降成 admin。
        let mut users = std::collections::BTreeMap::new();
        users.insert(
            "root@example.com".to_string(),
            UserRecord {
                id: "root@example.com".to_string(),
                role: "admin".to_string(),
                disabled: false,
                display: None,
            },
        );
        *hub_lock(&hub.users) = UsersConfig::Valid(UsersStore {
            source: UsersSource::File,
            users,
        });
        drop(guard);
        let (head, body) = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("释放管理写锁后请求应完成");
        worker.join().unwrap();
        assert!(
            head.contains("403"),
            "降权后写请求必须 403: {} {}",
            head,
            body
        );
        assert!(
            body.contains("等待管理写锁"),
            "必须是锁内二次鉴权拦下（而不是入口预检）: {}",
            body
        );
        assert!(
            !ws.join(".ui").join("rbac.json").exists(),
            "鉴权失败不能落盘角色矩阵"
        );
        let journal = ws.join(".ui").join("journal.jsonl");
        if journal.exists() {
            let (events, _) = ui_core::Journal::read(&journal).unwrap();
            assert!(
                !events
                    .iter()
                    .any(|e| e.str_at("kind") == Some("rbac/role-update-intent")),
                "鉴权失败不能先写 intent"
            );
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn role_matrix_must_keep_a_manageable_owner() {
        let ws = temp_workspace("admin-owner-invariant");
        let secret = "admin-owner-invariant-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);

        for (label, body) in [
            (
                "整表删除 owner",
                r#"{"roles":{"viewer":{"write":false,"audit":false,"manage":false}}}"#,
            ),
            (
                "整表清空 owner 管理权限",
                r#"{"roles":{"viewer":{"write":false,"audit":false,"manage":false},
                             "owner":{"write":true,"audit":true,"manage":false}}}"#,
            ),
            (
                "单角色清空 owner 管理权限",
                r#"{"name":"owner","write":true,"audit":true,"manage":false}"#,
            ),
        ] {
            let (head, out) = proxy_call(
                hub.clone(),
                "PUT",
                "/api/admin/roles",
                body,
                secret,
                "root@example.com",
                "owner",
            );
            assert!(head.contains("400"), "{} 应被拒绝: {} {}", label, head, out);
        }
        assert!(
            !ws.join(".ui").join("rbac.json").exists(),
            "被拒绝的 owner 更新不能留下落盘副作用"
        );
        let (rbac, _, _) = effective_state(&hub).unwrap();
        let owner = rbac.roles.get("owner").expect("owner 必须仍在内存矩阵里");
        assert!(owner.manage, "owner 的 manage 不能被清空");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn persist_failure_writes_update_error_audit() {
        let ws = temp_workspace("admin-persist-fail");
        let secret = "admin-persist-fail-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        // 用目录占住目标文件：rename 一定失败，但 journal 仍可写。
        std::fs::create_dir_all(ws.join(".ui").join("rbac.json")).unwrap();

        let (head, out) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/roles",
            r#"{"name":"operator","write":false,"audit":false,"manage":false}"#,
            secret,
            "root@example.com",
            "owner",
        );
        assert!(head.contains("500"), "落盘失败必须 500: {} {}", head, out);
        assert!(out.contains("\"applied\":false"), "不能声称已生效: {}", out);

        let (events, corrupt) =
            ui_core::Journal::read(ws.join(".ui").join("journal.jsonl")).unwrap();
        assert!(corrupt.is_none(), "审计日志不该损坏");
        let intent = events
            .iter()
            .position(|e| e.str_at("kind") == Some("rbac/role-update-intent"))
            .expect("先写 intent");
        let error = events
            .iter()
            .position(|e| e.str_at("kind") == Some("rbac/update-error"))
            .expect("落盘失败必须补 error 审计");
        assert!(intent < error, "intent 必须先于 error");
        let error_event = &events[error];
        assert_eq!(error_event.str_at("target"), Some("roles"));
        assert!(
            error_event.u64_at("intentSeq").unwrap_or(0) > 0,
            "error 审计要能对回 intent: {:?}",
            error_event
        );
        assert!(
            error_event
                .str_at("error")
                .map(|e| e.contains("rbac.json"))
                .unwrap_or(false),
            "error 审计要带落盘错误原文: {:?}",
            error_event
        );
        // 落盘失败时内存保持旧矩阵：operator 仍有 write。
        let (current, _, _) = effective_state(&hub).unwrap();
        assert!(
            current
                .roles
                .get("operator")
                .map(|p| p.write)
                .unwrap_or(false),
            "落盘失败不能把内存改成新矩阵"
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn user_persist_failure_writes_update_error_audit() {
        let ws = temp_workspace("admin-user-persist-fail");
        let secret = "admin-user-persist-fail-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        std::fs::create_dir_all(ws.join(".ui").join("users.json")).unwrap();

        let (head, out) = proxy_call(
            hub.clone(),
            "PUT",
            "/api/admin/users",
            r#"{"id":"alice@example.com","role":"operator"}"#,
            secret,
            "admin@example.com",
            "admin",
        );
        assert!(head.contains("500"), "落盘失败必须 500: {} {}", head, out);
        assert!(out.contains("\"applied\":false"), "不能声称已生效: {}", out);

        let (events, corrupt) =
            ui_core::Journal::read(ws.join(".ui").join("journal.jsonl")).unwrap();
        assert!(corrupt.is_none(), "审计日志不该损坏");
        let intent = events
            .iter()
            .position(|e| e.str_at("kind") == Some("rbac/user-update-intent"))
            .expect("先写 intent");
        let error = events
            .iter()
            .position(|e| e.str_at("kind") == Some("rbac/update-error"))
            .expect("落盘失败必须补 error 审计");
        assert!(intent < error, "intent 必须先于 error");
        let error_event = &events[error];
        assert_eq!(error_event.str_at("target"), Some("users"));
        assert!(error_event.u64_at("intentSeq").unwrap_or(0) > 0);
        let (_, users, _) = effective_state(&hub).unwrap();
        assert!(
            users.is_empty(),
            "落盘失败不能把用户写进内存表: {:?}",
            users
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn lab_report_rejects_traversal_and_windows_separators() {
        let ws = temp_workspace("lab-report");
        let bundles = ws.join("experiments");
        std::fs::create_dir_all(bundles.join("exp1")).unwrap();
        std::fs::write(bundles.join("exp1").join("report.md"), "REPORT-OK\n").unwrap();
        std::fs::write(ws.join("secret.txt"), "CANARY-LAB\n").unwrap();

        let mut hub = Hub::default();
        hub.workspace = ws.clone();
        hub.bundles = bundles.clone();
        let hub = Arc::new(hub);

        let (head, body) = http_get(hub.clone(), "/api/lab/report?name=exp1");
        assert!(head.contains("200 OK"), "{}", head);
        assert!(body.contains("REPORT-OK"), "正常包应能读: {}", body);

        for target in [
            "/api/lab/report?name=..%2Fsecret.txt",
            "/api/lab/report?name=..%5Csecret.txt",
            "/api/lab/report?name=%2Fetc%2Fpasswd",
            "/api/lab/report?name=exp1%2Freport.md",
            "/api/lab/report?name=..",
            "/api/lab/report?name=.",
            "/api/lab/report?name=..%2F..%2Fsecret.txt",
        ] {
            let (_head, body) = http_get(hub.clone(), target);
            assert!(body.contains("\"error\""), "{} 应被拒绝: {}", target, body);
            assert!(
                !body.contains("CANARY-LAB") && !body.contains("REPORT-OK"),
                "{} 泄露了工作区内容: {}",
                target,
                body
            );
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 命令构造是纯函数，所以 Windows 的 `cmd /C` 分支可以在 Linux 上断言。
    ///
    /// 这里只证明**构造正确**（程序名、`/C`、命令原文），不声称在真实
    /// Windows 上执行过；CI 没有 Windows runner。
    #[test]
    fn lab_shell_invocation_uses_cmd_on_windows_and_sh_elsewhere() {
        let command = "run --flag \"two words\" | tee out.txt";
        let (program, args) = lab_shell_invocation(LabShellPlatform::Windows, command);
        assert_eq!(program, "cmd", "Windows 分支必须是 cmd");
        assert_eq!(
            args,
            vec!["/C".to_string(), command.to_string()],
            "Windows 分支必须是 cmd /C <原命令>"
        );
        let (program, args) = lab_shell_invocation(LabShellPlatform::Unix, command);
        assert_eq!(program, "sh", "非 Windows 分支必须是 sh");
        assert_eq!(
            args,
            vec!["-c".to_string(), command.to_string()],
            "非 Windows 分支必须是 sh -c <原命令>"
        );
        // 命令原文不重排、不丢引号/管道；这就是 lab run 交给 shell 的字符串。
        assert_eq!(args[1], command);
        // 当前进程选中的平台必须与编译目标一致，避免 cfg 与枚举漂移。
        let expected = if cfg!(windows) {
            LabShellPlatform::Windows
        } else {
            LabShellPlatform::Unix
        };
        assert_eq!(LabShellPlatform::current(), expected);
        assert_eq!(lab_shell_invocation(expected, command).1[1], command);
    }

    #[test]
    fn local_ui_token_comparison_is_exact() {
        let ws = temp_workspace("token-exact");
        let mut hub = Hub::default();
        hub.workspace = ws.clone();
        hub.token = "s3cret-token".into();
        let hub = Arc::new(hub);
        let cookie = |value: &str| {
            http_request(
                hub.clone(),
                &format!(
                    "GET /api/state HTTP/1.1\r\nHost: test\r\nCookie: {}\r\nConnection: close\r\n\r\n",
                    value
                ),
            )
        };

        let (head, _) = cookie("theme=dark; ui_token=s3cret-token");
        assert!(head.contains("200 OK"), "正确 Cookie 应通过: {}", head);
        for wrong in [
            "ui_token=s3cret-token-extra",
            "xui_token=s3cret-token",
            "theme=ui_token=s3cret-token",
            "ui_token=",
        ] {
            let (head, _) = cookie(wrong);
            assert!(
                head.contains("401"),
                "错误 Cookie 必须 401: {} {}",
                wrong,
                head
            );
        }

        let (head, _) = http_get(hub.clone(), "/api/state?t=s3cret-token");
        assert!(
            head.contains("303"),
            "正确 query token 应种 Cookie: {}",
            head
        );
        let (head, _) = http_get(hub.clone(), "/api/state?t=s3cret-token-extra");
        assert!(head.contains("401"), "query token 不能按前缀匹配: {}", head);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn viewer_can_read_metrics_and_safe_files_but_not_sensitive_files() {
        let ws = temp_workspace("viewer-read");
        std::fs::create_dir_all(ws.join("notes")).unwrap();
        std::fs::write(ws.join("notes").join("a.md"), "hi\n").unwrap();
        std::fs::write(ws.join(".env"), "CANARY-VIEWER\n").unwrap();
        let secret = "viewer-read-secret"; // allowlist secret: 测试用假值
        let hub = trusted_hub(&ws, secret);
        *hub.ready.lock().unwrap() = Some(Json::obj(vec![(
            "workspace",
            Json::from(ws.to_string_lossy().to_string()),
        )]));

        let call = |path: &str| {
            proxy_call(
                hub.clone(),
                "GET",
                path,
                "",
                secret,
                "v@example.com",
                "viewer",
            )
        };

        // viewer 可以读运维指标与普通工作区文件（只读）。
        let (head, body) = call("/api/metrics");
        assert!(head.contains("200 OK"), "viewer 应能读 metrics: {}", head);
        assert!(body.contains("ui_up 1"), "{}", body);
        let (head, body) = call("/api/file?path=notes%2Fa.md");
        assert!(
            head.contains("200 OK"),
            "viewer 应能读普通文件: {} {}",
            head,
            body
        );
        assert!(body.contains("hi"), "{}", body);

        // 敏感文件仍按路径策略 403，不会因为“viewer 只读”而放宽。
        let (head, body) = call("/api/file?path=.env");
        assert!(head.contains("403"), "viewer 读敏感文件必须 403: {}", head);
        assert!(!body.contains("CANARY-VIEWER"), "{}", body);

        // 审计类读接口仍是 auditor/admin 的边界，viewer 不能借读权限绕过。
        let (head, _) = call("/api/reviews");
        assert!(head.contains("403"), "viewer 不能读 reviews: {}", head);
        let (head, _) = call("/api/audit/export");
        assert!(head.contains("403"), "viewer 不能导出审计: {}", head);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn trusted_proxy_requires_actor_and_write_role() {
        let ws = temp_workspace("m1");
        let secret = "proxy-secret-1";
        let hub = trusted_hub(&ws, secret);

        let (head, _) = http_get(hub.clone(), "/api/state");
        assert!(head.contains("401"), "无身份头必须 401: {}", head);

        // 有身份头、没带代理密钥：仍是 401。loopback 只说明"同机"，
        // 不说明"是那个代理"，这正是旧实现被本机进程伪造的那个洞。
        let forged = http_request(
            hub.clone(),
            "POST /api/say HTTP/1.1\r\nHost: test\r\nContent-Type: text/plain\r\nX-UI-User: o@example.com\r\nX-UI-Roles: operator\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx",
        );
        assert!(
            forged.0.contains("401"),
            "没有代理密钥的伪造身份必须 401: {}",
            forged.0
        );

        let wrong = http_request(
            hub.clone(),
            "POST /api/say HTTP/1.1\r\nHost: test\r\nContent-Type: text/plain\r\nX-UI-Proxy-Secret: not-the-secret\r\nX-UI-User: o@example.com\r\nX-UI-Roles: operator\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx",
        );
        assert!(wrong.0.contains("401"), "错误代理密钥必须 401: {}", wrong.0);

        let viewer = http_request(
            hub.clone(),
            "POST /api/say HTTP/1.1\r\nHost: test\r\nContent-Type: text/plain\r\nX-UI-Proxy-Secret: proxy-secret-1\r\nX-UI-User: v@example.com\r\nX-UI-Roles: viewer\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx",
        );
        assert!(viewer.0.contains("403"), "viewer 不能写: {}", viewer.0);

        let operator = http_request(
            hub.clone(),
            "POST /api/say HTTP/1.1\r\nHost: test\r\nContent-Type: text/plain\r\nX-UI-Proxy-Secret: proxy-secret-1\r\nX-UI-User: o@example.com\r\nX-UI-Roles: operator\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx",
        );
        assert!(
            operator.0.contains("200"),
            "operator 应能写: {}",
            operator.0
        );

        let auditor = http_request(
            hub,
            "GET /api/reviews HTTP/1.1\r\nHost: test\r\nX-UI-Proxy-Secret: proxy-secret-1\r\nX-UI-User: a@example.com\r\nX-UI-Roles: auditor\r\nConnection: close\r\n\r\n",
        );
        assert!(
            auditor.0.contains("200"),
            "auditor 应能读审计: {}",
            auditor.0
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 缺密钥必须 fail closed：启动直接报错，请求层面也一律 401。
    #[test]
    fn trusted_proxy_without_secret_fails_closed() {
        // 启动校验：受信代理必须配非空密钥。
        assert!(check_trusted_proxy_secret(Some("loopback"), None).is_err());
        assert!(check_trusted_proxy_secret(Some("loopback"), Some("")).is_err());
        assert!(check_trusted_proxy_secret(Some("loopback"), Some("   ")).is_err());
        // 不开受信代理时不需要密钥；开了就得有。
        assert!(check_trusted_proxy_secret(None, None).is_ok());
        assert!(check_trusted_proxy_secret(None, Some("unused")).is_ok());
        assert!(check_trusted_proxy_secret(Some("loopback"), Some("s")).is_ok());

        let ws = temp_workspace("m1-nosecret");
        let mut hub = Hub::default();
        hub.workspace = ws.clone();
        hub.trusted_proxy = Some("loopback".into());
        // trusted_proxy_secret 保持 None：等效于旧调用方/配置漏传。
        let hub = Arc::new(hub);

        let raw = "GET /api/state HTTP/1.1\r\nHost: test\r\nX-UI-Proxy-Secret: anything\r\nX-UI-User: o@example.com\r\nX-UI-Roles: operator\r\nConnection: close\r\n\r\n";
        let (head, _) = http_request(hub.clone(), raw);
        assert!(head.contains("401"), "没配密钥时必须 fail closed: {}", head);

        // 页面与快照同样要密钥：否则同机进程照样能打开聊天页看工作区。
        let (head, _) = http_get(hub.clone(), "/");
        assert!(head.contains("401"), "受信代理模式页面也要密钥: {}", head);
        let (head, _) = http_get(hub, "/snapshot");
        assert!(head.contains("401"), "受信代理模式快照也要密钥: {}", head);
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 密钥只用于比较，不进事件、不进 journal。
    #[test]
    fn proxy_secret_never_reaches_events_or_journal() {
        let ws = temp_workspace("m1-secret-log");
        std::fs::write(ws.join("a.txt"), "one\n").unwrap();
        let cp = ui_core::checkpoint::create(&ws, "before").unwrap();
        let id = cp.str_at("id").unwrap().to_string();
        std::fs::write(ws.join("a.txt"), "two\n").unwrap();
        let proxy_value = "not-a-real-credential";
        let hub = trusted_hub(&ws, proxy_value);
        let body = format!(
            "{{\"checkpoint\":\"{}\",\"accepted\":[\"all\"],\"confirm\":true}}",
            id
        );
        let (head, out) = http_request(
            hub.clone(),
            &format!(
                "POST /api/review HTTP/1.1\r\nHost: test\r\nContent-Type: application/json\r\nX-UI-Proxy-Secret: {}\r\nX-UI-User: o@example.com\r\nX-UI-Roles: operator\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                proxy_value,
                body.len(),
                body
            ),
        );
        assert!(head.contains("200 OK"), "{} {}", head, out);
        {
            let log = hub.log.lock().unwrap();
            let leaked: Vec<_> = log
                .iter()
                .filter(|(_, line)| line.contains(proxy_value))
                .map(|(n, _)| *n)
                .collect();
            assert!(
                leaked.is_empty(),
                "事件里不得出现代理密钥，命中 seq={:?}",
                leaked
            );
        }
        let jp = ws.join(".ui").join("journal.jsonl");
        let text = std::fs::read_to_string(&jp).unwrap_or_default();
        assert!(!text.is_empty(), "review 应写 journal");
        assert!(!text.contains(proxy_value), "journal 里不得出现代理密钥");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn checkpoint_diff_review_api_round_trip() {
        let ws = temp_workspace("api-review");
        std::fs::write(ws.join("a.txt"), "one\ntwo\n").unwrap();
        let cp = ui_core::checkpoint::create(&ws, "before").unwrap();
        let id = cp.str_at("id").unwrap().to_string();
        let hub = hub_for(&ws);

        let (head, listed) = http_get(hub.clone(), "/api/checkpoints");
        assert!(head.contains("200 OK"), "{}", head);
        let rows = ui_core::json::parse(listed.trim()).unwrap();
        assert!(rows
            .as_arr()
            .map(|a| a.iter().any(|r| r.str_at("id") == Some(id.as_str())))
            .unwrap_or(false));

        std::fs::write(ws.join("a.txt"), "one\nTWO\n").unwrap();
        let (head, diff) = http_get(hub.clone(), &format!("/api/diff?checkpoint={}", id));
        assert!(head.contains("200 OK"), "{}", head);
        let report = ui_core::json::parse(diff.trim()).unwrap();
        let hunk = report
            .arr_at("changes")
            .and_then(|c| c.first())
            .and_then(|c| c.arr_at("hunks"))
            .and_then(|h| h.first())
            .and_then(|h| h.str_at("id"))
            .expect("hunk id")
            .to_string();

        let body = format!(
            "{{\"checkpoint\":\"{}\",\"accepted\":[\"{}\"],\"confirm\":true}}",
            id, hunk
        );
        let (head, out) = http_post(hub.clone(), "/api/review", &body);
        assert!(head.contains("200 OK"), "{} {}", head, out);
        assert_eq!(
            std::fs::read_to_string(ws.join("a.txt")).unwrap(),
            "one\nTWO\n"
        );
        let (head, history) = http_get(hub.clone(), "/api/reviews");
        assert!(head.contains("200 OK"), "{}", head);
        let rows = ui_core::json::parse(history.trim()).unwrap();
        assert!(rows
            .as_arr()
            .map(|a| a.iter().any(|r| r.str_at("kind") == Some("review/apply")))
            .unwrap_or(false));
        let (events, corrupt) =
            ui_core::Journal::read(ws.join(".ui").join("journal.jsonl")).unwrap();
        assert!(corrupt.is_none(), "review 审计日志不该损坏");
        assert!(
            events
                .iter()
                .any(|e| e.str_at("kind") == Some("review/apply")),
            "review 必须写进 journal 审计链"
        );
        let intent = events
            .iter()
            .position(|e| e.str_at("kind") == Some("review/intent"))
            .expect("review/intent 必须先落账");
        let apply = events
            .iter()
            .position(|e| e.str_at("kind") == Some("review/apply"))
            .expect("review/apply");
        assert!(intent < apply, "intent 必须先于 apply");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn cross_origin_post_is_rejected_before_it_reaches_the_agent() {
        let ws = temp_workspace("csrf");
        let hub = hub_for(&ws);
        let body = "{\"text\":\"rm -rf\"}";
        let raw = format!(
            "POST /api/say HTTP/1.1\r\nHost: 127.0.0.1:1\r\nOrigin: http://127.0.0.1:9999\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let (head, body) = http_request(hub, &raw);
        assert!(
            head.contains("403"),
            "cross-origin POST must be 403: {} body={}",
            head,
            body
        );
        assert!(body.contains("cross-origin"), "{}", body);
    }

    #[test]
    fn approve_route_needs_the_exact_approval_identity() {
        // 回归：`/api/approve` 过去只看 verdict——老页面、双击、别的标签页，
        // 谁都能把答案投给当前那张卡。现在必须点名，认错人则原审批继续等。
        let ws = temp_workspace("approve-route");
        let hub = hub_for(&ws);
        let (tx, _rx) = channel::<ApprovalResponse>();
        *hub.approval.lock().unwrap() = Some(PendingApproval {
            approval_id: "ap-1-0".into(),
            call_id: "call-1".into(),
            tx,
        });
        let (_head, out) = http_post(
            hub.clone(),
            "/api/approve",
            r#"{"verdict":"allow","approvalId":"ap-0-9","callId":"call-0"}"#,
        );
        assert!(
            out.contains("\"reason\":\"stale\""),
            "认错人要能分辨: {}",
            out
        );
        assert!(
            out.contains("\"expectedApprovalId\":\"ap-1-0\""),
            "要告诉页面当前是哪张卡: {}",
            out
        );
        assert!(
            hub.approval.lock().unwrap().is_some(),
            "被拒绝的回执不能把原审批一起丢掉"
        );
        // 没有等待者时也不能假装成功
        let pending = hub.approval.lock().unwrap().take();
        drop(pending);
        let (_head, out) = http_post(
            hub.clone(),
            "/api/approve",
            r#"{"verdict":"allow","approvalId":"ap-1-0","callId":"call-1"}"#,
        );
        assert!(
            out.contains("\"reason\":\"no-pending-approval\""),
            "审批已结束时要说清楚: {}",
            out
        );
        // 点名对上：allow 还要区分 once / session
        let (tx, rx) = channel::<ApprovalResponse>();
        *hub.approval.lock().unwrap() = Some(PendingApproval {
            approval_id: "ap-2-0".into(),
            call_id: "call-2".into(),
            tx,
        });
        let (_head, out) = http_post(
            hub.clone(),
            "/api/approve",
            r#"{"verdict":"always","approvalId":"ap-2-0","callId":"call-2"}"#,
        );
        assert!(out.contains("\"ok\":true"), "{}", out);
        assert!(
            out.contains("\"scope\":\"session\""),
            "作用域必须回显: {}",
            out
        );
        assert_eq!(rx.recv().unwrap(), ApprovalResponse::allow_session());

        // 认错人时也要说清用的是哪个词——否则页面只显示"没批下来"，
        // 人会去点第二次，而不是改自己写的 verdict。
        let (tx, _rx) = channel::<ApprovalResponse>();
        *hub.approval.lock().unwrap() = Some(PendingApproval {
            approval_id: "ap-3-0".into(),
            call_id: "call-3".into(),
            tx,
        });
        let (_head, out) = http_post(
            hub.clone(),
            "/api/approve",
            r#"{"verdict":"yes-pls","approvalId":"ap-9","callId":"call-9"}"#,
        );
        assert!(out.contains("\"reason\":\"stale\""), "{}", out);
        assert!(
            out.contains("\"verdict\":\"deny\""),
            "不认识的词要如实按拒绝回显: {}",
            out
        );
        assert!(out.contains("note"), "要说明为什么是拒绝: {}", out);

        // 认得词但没点名：仍然只是 stale，不该带 note
        let (_head, out) = http_post(
            hub.clone(),
            "/api/approve",
            r#"{"verdict":"allow","approvalId":"ap-9","callId":"call-9"}"#,
        );
        assert!(out.contains("\"reason\":\"stale\""), "{}", out);
        assert!(!out.contains("\"note\""), "认识的词不该被提醒: {}", out);

        // 点名的未知词：按拒绝处理但要说出来
        let (tx, rx) = channel::<ApprovalResponse>();
        *hub.approval.lock().unwrap() = Some(PendingApproval {
            approval_id: "ap-4-0".into(),
            call_id: "call-4".into(),
            tx,
        });
        let (_head, out) = http_post(
            hub.clone(),
            "/api/approve",
            r#"{"approvalId":"ap-4-0","callId":"call-4"}"#,
        );
        assert!(out.contains("\"ok\":true"), "{}", out);
        assert!(out.contains("\"verdict\":\"deny\""), "{}", out);
        assert!(out.contains("note"), "缺 verdict 也要说明: {}", out);
        // 账本上还得更正"是谁替人做的决定"：没人答 ≠ 有人说了不。
        assert_eq!(
            rx.recv().unwrap(),
            ApprovalResponse::deny().via("unknown-word")
        );
    }

    #[test]
    fn cancel_route_separates_running_from_queued() {
        // 回归：「停止」曾只有一个全局令牌——排队中的消息撤不掉，
        // 而且取消状态会顺着令牌流到下一条消息。
        let ws = temp_workspace("cancel-route");
        let hub = hub_for(&ws);
        let (_head, out) = http_post(hub.clone(), "/api/cancel", "{}");
        assert!(
            out.contains("\"ok\":false"),
            "空闲时不该谎称停了什么: {}",
            out
        );
        assert!(out.contains("idle"), "{}", out);

        let first = hub.new_task("第一条".into());
        let second = hub.new_task("第二条".into());
        *hub.active.lock().unwrap() = Some(first.clone());
        hub.enqueue(&second);
        // 只撤排在后面的那条
        let (_head, out) = http_post(hub.clone(), "/api/cancel", r#"{"taskId":"t2"}"#);
        assert!(out.contains("queued:t2"), "{}", out);
        assert!(second.cancel.is_cancelled(), "撤掉的那条必须带已取消令牌");
        assert!(!first.cancel.is_cancelled(), "正在跑的那轮不该被牵连");
        // 不带 taskId：停在正在跑的
        let (_head, out) = http_post(hub.clone(), "/api/cancel", "{}");
        assert!(out.contains("running:t1"), "{}", out);
        assert!(first.cancel.is_cancelled());
        // 状态查询要能告诉页面「在跑哪个 / 队列里还有谁」
        *hub.active.lock().unwrap() = None;
        let third = hub.new_task("第三条".into());
        hub.enqueue(&third);
        let (_head, state) = http_get(hub, "/api/state");
        assert!(
            state.contains("\"taskId\":null"),
            "空闲时不该有在跑的任务: {}",
            state
        );
        assert!(
            state.contains("\"queued\":[\"t3\"]"),
            "排队列表要能看见: {}",
            state
        );
    }

    /// 清单是进程级共享状态，而 `cargo test` 多线程跑用例：碰它的那个用例
    /// 自己串行。用例会结束在空清单上，所以别的用例不受牵连。
    fn private_list_guard() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
        LOCK.get_or_init(|| std::sync::Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn declared_private_paths_stay_invisible_to_the_browser() {
        let _g = private_list_guard();
        ui_core::protected::set_privates(&["vendor/keys"]).unwrap();
        let ws = temp_workspace("priv");
        std::fs::create_dir_all(ws.join("vendor").join("keys")).unwrap();
        std::fs::write(ws.join("vendor").join("keys").join("deploy.pem"), "PRIV").unwrap();
        std::fs::create_dir_all(ws.join("vendor").join("licenses")).unwrap();
        std::fs::write(ws.join("vendor").join("licenses").join("MIT.txt"), "ok").unwrap();
        std::fs::create_dir_all(ws.join("notes")).unwrap();
        std::fs::write(ws.join("notes").join("a.md"), "hi").unwrap();
        let hub = hub_for(&ws);

        // 直达文件：多段声明也要挡住，判定看的是完整路径而不是最后一段名字
        for target in [
            "/api/file?path=vendor/keys/deploy.pem",
            "/api/tree?path=vendor/keys",
            "/api/tree?path=vendor%2Fkeys%2Fdeploy.pem",
        ] {
            let (_head, body) = http_get(hub.clone(), target);
            assert!(
                body.contains("\"error\""),
                "{} 应当被拒绝: {}",
                target,
                body
            );
            assert!(!body.contains("PRIV"), "{} 泄露了内容: {}", target, body);
        }

        // 父目录的列表里不能出现 `keys`：名字本身是信息，而且点了就该 404
        let (head, body) = http_get(hub.clone(), "/api/tree?path=vendor");
        assert!(head.contains("200 OK"), "{}", head);
        assert!(
            !body.contains("keys"),
            "列表里露出了声明的隐私目录: {}",
            body
        );
        assert!(
            body.contains("licenses"),
            "同级的正常目录被误伤了: {}",
            body
        );

        // 没声明过的路径一切照旧——否则这条测试只是在证明"全挡了"
        let (head, body) = http_get(hub.clone(), "/api/file?path=notes/a.md");
        assert!(head.contains("200 OK"), "{}", head);
        assert!(body.contains("hi"), "{}", body);

        let _ = std::fs::remove_dir_all(&ws);
        ui_core::protected::set_privates(&[]).unwrap();
    }

    #[test]
    fn tree_rejects_absolute_and_secret_paths() {
        // 回归：`/api/tree` 曾只过滤 `..`，于是 ?path=/etc 能列宿主机目录、
        // ?path=secrets 能列密钥目录。修法是与 /api/file 共用 resolve_in_workspace。
        let ws = temp_workspace("tree");
        std::fs::create_dir_all(ws.join("secrets")).unwrap();
        std::fs::write(ws.join("secrets").join("token.txt"), "s3cr3t").unwrap();
        std::fs::create_dir_all(ws.join("src")).unwrap();
        std::fs::write(ws.join("src").join("a.js"), "export const a = 1;\n").unwrap();

        // 正常子目录仍然能列（别把功能修坏）
        let (head, body) = http_get(hub_for(&ws), "/api/tree?path=src");
        assert!(head.contains("200 OK"), "{}", head);
        assert!(body.contains("\"a.js\""), "正常目录应能列出: {}", body);

        for target in [
            "/api/tree?path=/etc",
            "/api/tree?path=%2Fetc",
            "/api/tree?path=secrets",
            "/api/tree?path=..%2F..%2Fetc",
        ] {
            let (_head, body) = http_get(hub_for(&ws), target);
            assert!(
                body.contains("\"error\""),
                "{} 应当被拒绝: {}",
                target,
                body
            );
            assert!(
                !body.contains("token.txt"),
                "{} 泄露了 secrets: {}",
                target,
                body
            );
            assert!(
                !body.contains("\"passwd\""),
                "{} 泄露了宿主机目录: {}",
                target,
                body
            );
        }

        // 根目录列表也不该出现 secrets 这个名字（名字本身也是信息）
        let (_head, root_body) = http_get(hub_for(&ws), "/api/tree");
        assert!(
            !root_body.contains("secrets"),
            "根列表不应出现 secrets: {}",
            root_body
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[cfg(unix)]
    #[test]
    fn tree_rejects_symlink_escape() {
        // canonicalize 必须解掉符号链接：工作区里一个指向 /etc 的链接不能变成后门。
        let ws = temp_workspace("symlink");
        std::os::unix::fs::symlink("/etc", ws.join("escape")).unwrap();
        let (_head, body) = http_get(hub_for(&ws), "/api/tree?path=escape");
        assert!(body.contains("\"error\""), "符号链接越界应被拒绝: {}", body);
        assert!(!body.contains("\"passwd\""), "泄露了 /etc: {}", body);
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn file_preview_uses_the_same_path_guard() {
        // /api/file 换用共享校验后不能把正常预览修坏，也不能放过 secrets。
        let ws = temp_workspace("file");
        std::fs::create_dir_all(ws.join("src")).unwrap();
        std::fs::write(ws.join("src").join("a.js"), "export const a = 1;\n").unwrap();
        std::fs::create_dir_all(ws.join("secrets")).unwrap();
        std::fs::write(ws.join("secrets").join("token.txt"), "s3cr3t").unwrap();
        // 大小写变体必须一起挡：Windows 文件系统不区分大小写，只挡小写等于没挡。
        std::fs::create_dir_all(ws.join("Secrets")).unwrap();
        std::fs::write(ws.join("Secrets").join("token.txt"), "s3cr3t-caps").unwrap();
        // .ui 里是整轮提示词与工具结果——它是隐私边界，不是"隐藏目录"。
        std::fs::create_dir_all(ws.join(".ui")).unwrap();
        std::fs::write(
            ws.join(".ui").join("journal.jsonl"),
            "{\"kind\":\"prompt/snapshot\"}",
        )
        .unwrap();
        // target/node_modules 只是噪音，但走的是同一个判据，不能有旁路。
        std::fs::create_dir_all(ws.join("target")).unwrap();
        std::fs::write(ws.join("target").join("build.txt"), "artifact").unwrap();
        std::fs::create_dir_all(ws.join("node_modules")).unwrap();
        std::fs::write(ws.join("node_modules").join("pkg.txt"), "dep").unwrap();

        let (_head, ok) = http_get(hub_for(&ws), "/api/file?path=src%2Fa.js");
        assert!(ok.contains("\"ok\":true"), "正常文件应能预览: {}", ok);
        assert!(ok.contains("export const a = 1"), "{}", ok);

        for target in [
            "/api/file?path=/etc/passwd",
            "/api/file?path=%2Fetc%2Fpasswd",
            "/api/file?path=secrets%2Ftoken.txt",
            "/api/file?path=..%2Fetc%2Fpasswd",
            "/api/file?path=Secrets%2Ftoken.txt",
            "/api/file?path=SECRETS%2Ftoken.txt",
            "/api/file?path=.ui%2Fjournal.jsonl",
            "/api/file?path=%2Eui%2Fjournal.jsonl",
            "/api/file?path=target%2Fbuild.txt",
            "/api/file?path=node_modules%2Fpkg.txt",
            "/api/file?path=src%2F..%2F..%2Fetc%2Fpasswd",
        ] {
            let (_head, body) = http_get(hub_for(&ws), target);
            assert!(
                body.contains("\"ok\":false"),
                "{} 应被拒绝: {}",
                target,
                body
            );
            assert!(
                !body.contains("s3cr3t"),
                "{} 泄露了 secrets: {}",
                target,
                body
            );
            assert!(
                !body.contains("prompt/snapshot"),
                "{} 泄露了内核日志: {}",
                target,
                body
            );
        }
        // 根列表同理：名字本身也是信息——"这里有 .ui/有 journal"已经泄了一半。
        let (_head, root) = http_get(hub_for(&ws), "/api/tree");
        for leak in [
            "secrets",
            "Secrets",
            ".ui",
            "journal",
            "target",
            "node_modules",
        ] {
            assert!(
                !root.contains(&format!("\"name\":\"{leak}\"")),
                "根列表出现了 {leak}: {root}"
            );
        }
        assert!(root.contains("\"src\""), "正常目录仍要能列出: {root}");
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 敏感单文件（`.env*`、私钥、证书）在网页端也没有旁路：`/api/file` 403，
    /// `/api/tree` 不列出名字。判据与工具读入口共用 `protected` 那一份清单，
    /// 所以 `notes/looks-safe.txt -> .env` 这种别名也按真实名字挡住。
    #[test]
    fn sensitive_files_are_forbidden_in_the_browser() {
        let ws = temp_workspace("sensitive");
        std::fs::write(ws.join(".env"), "TOKEN=sk-CANARY-SENSITIVE\n").unwrap();
        std::fs::write(ws.join(".env.local"), "TOKEN=sk-CANARY-SENSITIVE\n").unwrap();
        std::fs::write(ws.join("id_rsa"), "PRIVATE-KEY\n").unwrap();
        std::fs::write(ws.join("server.key"), "PRIVATE-KEY\n").unwrap();
        std::fs::create_dir_all(ws.join("certs")).unwrap();
        std::fs::write(ws.join("certs").join("deploy.pem"), "PRIVATE-KEY\n").unwrap();
        std::fs::create_dir_all(ws.join("notes")).unwrap();
        std::fs::write(ws.join("notes").join("a.md"), "hi\n").unwrap();
        let hub = hub_for(&ws);

        for target in [
            "/api/file?path=.env",
            "/api/file?path=.env.local",
            "/api/file?path=id_rsa",
            "/api/file?path=server.key",
            "/api/file?path=certs%2Fdeploy.pem",
        ] {
            let (head, body) = http_get(hub.clone(), target);
            assert!(head.contains("403"), "{} 应 403: {}", target, head);
            assert!(body.contains("\"ok\":false"), "{}: {}", target, body);
            assert!(!body.contains("CANARY"), "{} 泄露了内容: {}", target, body);
            assert!(
                !body.contains("PRIVATE-KEY"),
                "{} 泄露了内容: {}",
                target,
                body
            );
        }

        // 正常文件照旧能预览：别把功能一起修坏
        let (head, body) = http_get(hub.clone(), "/api/file?path=notes%2Fa.md");
        assert!(head.contains("200 OK"), "{}", head);
        assert!(body.contains("hi"), "{}", body);

        // 根列表与子目录都不出现这些名字（名字本身也是信息）
        for target in ["/api/tree", "/api/tree?path=certs"] {
            let (_head, body) = http_get(hub.clone(), target);
            for leak in [".env", "id_rsa", "server.key", "deploy.pem"] {
                assert!(
                    !body.contains(&format!("\"name\":\"{}\"", leak)),
                    "{} 列出了 {}: {}",
                    target,
                    leak,
                    body
                );
            }
        }
        let (_head, root) = http_get(hub.clone(), "/api/tree");
        assert!(root.contains("\"notes\""), "别把所有东西都藏起来: {}", root);

        // 软链别名：列表里看不见，直达 403
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(ws.join(".env"), ws.join("notes").join("looks-safe.txt"))
                .unwrap();
            let (_h, tree) = http_get(hub.clone(), "/api/tree?path=notes");
            assert!(
                !tree.contains("looks-safe.txt"),
                "指向 `.env` 的别名不该出现在列表里: {}",
                tree
            );
            let (head, body) = http_get(hub.clone(), "/api/file?path=notes%2Flooks-safe.txt");
            assert!(head.contains("403"), "软链别名应 403: {}", head);
            assert!(!body.contains("CANARY"), "{}", body);
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn tool_cache_is_isolated_by_session() {
        let hub = Arc::new(Hub::default());
        *hub.session.lock().unwrap() = "a".into();
        let id = hub
            .store_tool_redacted("shell", &ToolResult::ok("secret-output"))
            .0;
        *hub.session.lock().unwrap() = "b".into();
        assert!(
            hub.tool(id).is_none(),
            "切到 b 后不能按 id 读到 a 的工具全文"
        );
        *hub.session.lock().unwrap() = "a".into();
        assert!(hub.tool(id).is_some());
    }

    #[test]
    fn hub_log_is_capped_and_reports_the_missing_window() {
        let hub = Arc::new(Hub::default());
        for i in 0..5_050u64 {
            hub.push(Json::obj(vec![
                ("type", Json::from("note")),
                ("i", Json::from(i)),
            ]));
        }
        let log = hub_lock(&hub.log);
        assert_eq!(log.len(), 5_000);
        let first = log.first().map(|(n, _)| *n).unwrap();
        let last = log.last().map(|(n, _)| *n).unwrap();
        assert_eq!(first, 51);
        assert_eq!(last, 5_050);
        assert_eq!(hub.min_seq(), first);
    }

    #[test]
    fn poisoning_the_hub_log_does_not_kill_future_pushes() {
        let hub = Arc::new(Hub::default());
        let h = Arc::clone(&hub);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = h.log.lock().unwrap();
            panic!("intentional lock poison");
        }));
        hub.push(Json::obj(vec![("type", Json::from("note"))]));
        assert_eq!(hub_lock(&hub.log).len(), 1);
    }

    #[test]
    fn replays_journal_into_chat_events() {
        let ws = temp_workspace("replay-journal");
        let path = ws.join(".ui").join("journal.jsonl");
        let mut journal = ui_core::Journal::open(&path).unwrap();
        journal
            .append(
                "turn/start",
                Json::obj(vec![("prompt", Json::from("旧问题"))]),
            )
            .unwrap();
        journal
            .append(
                "model/response",
                Json::obj(vec![("content", Json::from("旧回答"))]),
            )
            .unwrap();
        journal
            .append(
                "tool/output",
                Json::obj(vec![
                    ("tool", Json::from("fs_read")),
                    ("ok", Json::Bool(true)),
                    ("text", Json::from("文件内容")),
                ]),
            )
            .unwrap();
        journal
            .append("turn/end", Json::obj(vec![("reason", Json::from("done"))]))
            .unwrap();
        journal
            .append(
                "review/apply",
                Json::obj(vec![
                    ("actor", Json::from("web")),
                    ("checkpoint", Json::from("cp-test")),
                    ("written", Json::from(1)),
                    ("removed", Json::from(0)),
                ]),
            )
            .unwrap();
        drop(journal);

        let hub = hub_for(&ws);
        *hub.session.lock().unwrap() = "default".into();
        replay_journal_into_hub_mode(&hub, &path, false);
        let log = hub.log.lock().unwrap();
        let types: Vec<String> = log
            .iter()
            .filter_map(|(_, line)| ui_core::json::parse(line).ok())
            .filter_map(|e| e.str_at("type").map(str::to_string))
            .collect();
        assert_eq!(
            types,
            vec!["user", "assistant", "tool", "turn", "review"]
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn replay_prefers_safe_failure_summary_and_never_shows_private_file_pointer() {
        let ws = temp_workspace("replay-failed-tool-summary");
        let path = ws.join(".ui").join("journal.jsonl");
        let mut journal = ui_core::Journal::open(&path).unwrap();
        for payload in [
            Json::obj(vec![
                ("tool", Json::from("shell")),
                ("ok", Json::Bool(false)),
                ("text", Json::from("stdout before failure\n\n[错误] 退出码 7")),
            ]),
            Json::obj(vec![
                ("tool", Json::from("shell")),
                ("ok", Json::Bool(false)),
                ("text", Json::from("")),
                ("withheld", Json::from("secrets/**")),
                ("file", Json::from(".ui/tool-private/private-pointer.txt")),
                ("chars", Json::from(99)),
            ]),
        ] {
            journal.append("tool/output", payload).unwrap();
        }
        drop(journal);

        let hub = hub_for(&ws);
        replay_journal_into_hub_mode(&hub, &path, false);
        let details: Vec<String> = hub_lock(&hub.log)
            .iter()
            .filter_map(|(_, line)| ui_core::json::parse(line).ok())
            .filter(|event| event.str_at("type") == Some("tool"))
            .map(|event| event.str_at("detail").unwrap_or("").to_string())
            .collect();
        assert_eq!(
            details,
            vec![
                "退出码 7".to_string(),
                "工具执行失败（输出已按隐私清单扣留）".to_string(),
            ]
        );
        assert!(!hub_lock(&hub.log)
            .iter()
            .any(|(_, line)| line.contains("private-pointer.txt")));
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn snapshot_limit_only_embeds_the_recent_window() {
        let ws = temp_workspace("snapshot-limit");
        let hub = hub_for(&ws);
        for i in 0..10 {
            hub.push(Json::obj(vec![
                ("type", Json::from("note")),
                ("i", Json::from(i)),
            ]));
        }
        let page = snapshot_page(&hub, Some(3));
        assert_eq!(
            page.matches("\"type\":\"note\"").count(),
            3,
            "snapshot?limit=3 只应嵌入最近 3 条事件"
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn ready_metadata_is_redacted_in_snapshot_and_apis() {
        const CANARY: &str = "AKIAWEBREADYTESTCANARY"; // allowlist secret（测试夹具，非真凭据）
        let ws = temp_workspace("snapshot-ready-redaction");
        let hub = hub_for(&ws);
        *hub.ready.lock().unwrap() = Some(Json::obj(vec![
            ("workspace", Json::from(format!("/ws/{}", CANARY))),
            ("model", Json::from(CANARY)),
        ]));
        for path in ["/snapshot", "/api/ready", "/api/meta"] {
            let (head, body) = http_get(hub.clone(), path);
            assert!(head.contains("200 OK"), "{} {}", path, head);
            assert!(
                !body.contains(CANARY),
                "{} 不能带 ready 明文: {}",
                path,
                body
            );
            assert!(
                body.contains("[REDACTED:"),
                "{} 应保留脱敏标记: {}",
                path,
                body
            );
        }
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn snapshot_escapes_script_close_in_events() {
        // 回归：日志 JSON 直接插进 <script>，内容里的 </script> 会截断脚本
        //（快照打不开 + 存储型 XSS）。输出时必须转义成 \u003c/。
        let ws = temp_workspace("snapshot");
        let hub = hub_for(&ws);
        let evil = "</script><script>alert(1)</script>";
        // ready 里的 workspace/model 同样来自外部输入（启动参数、模型名）
        *hub.ready.lock().unwrap() = Some(Json::obj(vec![
            ("workspace", Json::from(evil)),
            ("model", Json::from(evil)),
        ]));
        hub.push(Json::obj(vec![
            ("type", Json::from("user")),
            ("text", Json::from(evil)),
        ]));

        let (head, page) = http_get(hub, "/snapshot");
        assert!(head.contains("200 OK"), "{}", head);
        assert!(page.contains("window.__UI_BOOT__"), "快照应包含引导数据");
        assert!(
            page.contains("\\u003c/script>"),
            "事件里的 </script> 必须被转义"
        );
        assert!(
            !page.contains("<script>alert(1)"),
            "不应留下可执行的注入标签"
        );

        // 标签数量：只允许注入点自己那一个 <script>，日志内容不能新增标签。
        assert_eq!(
            page.matches("<script").count(),
            CHAT_HTML.matches("<script").count() + 1,
            "script 开标签只应多出注入点的那一个"
        );
        assert_eq!(
            page.matches("</script>").count(),
            CHAT_HTML.matches("</script>").count() + 1,
            "script 闭标签只应多出注入点的那一个"
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn oversized_body_is_rejected_with_413() {
        // 回归：按 Content-Length 直接分配 Vec，超大请求能打爆内存。
        // 现在超限立即 413 + Connection: close，且不读正文。
        let ws = temp_workspace("body");
        let raw = format!(
            "POST /api/say HTTP/1.1\r\nHost: test\r\nContent-Length: {}\r\n\r\n",
            MAX_BODY + 1
        );
        let (head, _body) = http_request(hub_for(&ws), &raw);
        assert!(head.starts_with("HTTP/1.1 413"), "应当返回 413: {}", head);
        assert!(
            head.to_ascii_lowercase().contains("connection: close"),
            "413 后必须关闭连接: {}",
            head
        );
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn make_token_is_hex_from_os_randomness() {
        let a = make_token().expect("系统随机源必须可用");
        let b = make_token().expect("系统随机源必须可用");
        assert_eq!(a.len(), 32, "16 字节应当编码成 32 位十六进制: {}", a);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()), "{}", a);
        assert_ne!(a, b, "两次令牌不能相同");
    }

    #[test]
    fn project_picker_disabled_with_trusted_proxy() {
        let kids = Mutex::new(Vec::new());
        let err = open_project_url(".", "tok", true, None, &kids).unwrap_err();
        assert!(err.contains("受信代理"), "{}", err);
    }

    #[test]
    fn token_entropy_failure_is_hard() {
        // 随机源失败不能退回“时间 + pid”派生，必须把错误往上抛（serve 因此退出）。
        let mut asked = 0;
        let out = make_token_with(|_| {
            asked += 1;
            Err("no entropy".to_string())
        });
        assert_eq!(asked, 1, "必须真的去取随机数");
        assert!(out.is_err(), "随机源失败时必须硬失败");
    }

    #[cfg(unix)]
    #[test]
    fn urandom_is_the_entropy_source() {
        let mut a = [0u8; 16];
        let mut b = [0u8; 16];
        fill_random(&mut a).expect("/dev/urandom 应可读");
        fill_random(&mut b).expect("/dev/urandom 应可读");
        assert_ne!(a, b, "两次随机数不应相同");
        assert!(
            fill_random_from(
                std::path::Path::new("/definitely/not/a/random/source"),
                &mut a
            )
            .is_err(),
            "打不开随机源必须返回错误，而不是静默降级"
        );
    }
}
