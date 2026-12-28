//! Contract 1: one step, one immutable prompt snapshot.
//!
//! The prompt is not a string a plugin mutates on the way out. It is a list of
//! attributed sections, each priced, hashed and journaled, which is what makes a
//! step diffable, replayable and billable.
//!
//! The `env` section is generated from the live process and then *verified*. If
//! the harness cannot prove a claim (workspace missing, temp unusable), it says
//! so instead of handing the model a fiction.

use crate::budget::estimate_tokens;
use crate::sha256;
use crate::tools::Tool;
use std::fs;
use std::path::{Path, PathBuf};

/// Distinguishes concurrent environment probes inside one process.
static PROBE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

const CORE: &str = "你是 UI 里的执行代理。工作方式：

1. 先看清楚再做。改动前用 fs_read 读原文，别凭记忆改。
2. 一次只做一件可验证的事；做完用工具确认结果，不要仅凭推理宣布完成。
3. 工具调用是唯一的副作用来源；没有调用就等于没做。
4. 失败就报告失败，不要用「应该可以」替代验证。
5. 需要人做决定时停下来问，不要猜。
6. 只修改任务明确要求的文件；临时验证文件必须清理，不得留下。";

#[derive(Debug, Clone)]
pub struct Env {
    pub os: String,
    pub runtime: String,
    pub cwd: PathBuf,
    pub workspace: PathBuf,
    pub workspace_ok: bool,
    pub shell: String,
    pub temp: PathBuf,
    pub temp_ok: bool,
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

impl Env {
    pub fn render(&self) -> String {
        let mut lines = vec![
            format!("os: {}", self.os),
            format!("runtime: {}", self.runtime),
            format!(
                "workspace: {}{}",
                self.workspace.display(),
                if self.workspace_ok { "" } else { "  ⚠ 不存在" }
            ),
            format!("cwd: {}", self.cwd.display()),
            format!("shell: {}", self.shell),
            format!(
                "temp: {}{}",
                self.temp.display(),
                if self.temp_ok { "" } else { "  ⚠ 不可写" }
            ),
        ];
        lines.extend(self.notes.iter().cloned());
        lines.extend(self.warnings.iter().map(|w| format!("⚠ {}", w)));
        lines.join("\n")
    }
}

pub fn inspect_environment(workspace: &Path) -> Env {    let mut warnings = Vec::new();
    let mut notes = Vec::new();

    let workspace_ok = fs::metadata(workspace).map(|m| m.is_dir()).unwrap_or(false);
    if !workspace_ok {
        warnings.push(format!("workspace 不存在或不是目录: {}", workspace.display()));
    }

    let temp = std::env::temp_dir();
    // A per-call unique probe: two threads inspecting the environment at once
    // must not fight over one path (that race made the snapshot non-deterministic).
    let seq = PROBE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let probe = temp.join(format!("ui-probe-{}-{}", std::process::id(), seq));
    let wrote = match fs::write(&probe, b"") {
        Ok(_) => Ok(()),
        Err(e) => Err(e.to_string()),
    };
    let cleaned = match fs::remove_file(&probe) {
        Ok(_) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    let temp_ok = wrote.is_ok() && cleaned;
    if !temp_ok {
        // 带上真实原因：Windows 上「不可写」可能是杀软、权限或路径问题，
        // 只说「不可写」会让人无从下手。
        let why = match &wrote {
            Err(e) => e.clone(),
            Ok(_) => "能写但删不掉".to_string(),
        };
        warnings.push(format!(
            "临时目录不可写: {} —— {}（工具可能把临时文件写进工作区）",
            temp.display(),
            why
        ));
    }

    let shell = if cfg!(windows) {
        "cmd /C (Windows)"
    } else {
        "sh -c (POSIX)"
    }
    .to_string();

    if cfg!(windows) {
        // 说实话：实际执行的是 `cmd /C`。曾经这里写的是 PowerShell 方言，
        // 于是 `echo $env:USERNAME` 会**静默输出字面量**且 ok=true——比报错更坏。
        notes.push(
            "本机是 Windows：命令由 `cmd /C` 执行，环境变量用 %NAME%。\
             PowerShell 语法（$env:NAME、Write-Output、$x=1）在这里不成立。"
                .to_string(),
        );
    }
    notes.push(
        "工具里的相对路径一律相对 workspace 解析；不要把 workspace 目录名再拼进路径。"
            .to_string(),
    );
    // 项目测试入口：只做保守探测，不替模型猜一个不存在的命令。
    let venv_python = [".venv", "venv", "env", ".virtualenv"]
        .iter()
        .map(|name| {
            let root = workspace.join(name);
            if cfg!(windows) {
                root.join("Scripts").join("python.exe")
            } else {
                root.join("bin").join("python")
            }
        })
        .find(|p| p.is_file());
    if let Some(py) = &venv_python {
        notes.push(format!(
            "project python venv: {}（项目测试优先用它，不要只用系统 Python）",
            py.display()
        ));
    }
    if let Ok(py) = std::env::var("UI_TEST_PYTHON") {
        let py = py.trim();
        if !py.is_empty() {
            notes.push(format!("project python: {}（由 UI_TEST_PYTHON 指定）", py));
        }
    }
    let python_tests = ["pyproject.toml", "pytest.ini", "tox.ini", "setup.cfg"]
        .iter()
        .any(|name| workspace.join(name).is_file());
    if python_tests {
        notes.push(
            "project python 测试线索：可先试 `python -m pytest`（使用上面的项目解释器）；系统 Python 缺模块不等于项目测试失败。"
                .to_string(),
        );
    }
    if workspace.join("package.json").is_file() {
        notes.push("project node 测试线索：查看 package.json 的 scripts.test，再运行对应的测试命令。".to_string());
    }
    if workspace.join("Cargo.toml").is_file() {
        notes.push("project rust 测试线索：`cargo test`。".to_string());
    }

    Env {
        os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        runtime: format!("rust (ui {})", env!("CARGO_PKG_VERSION")),
        cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        workspace: workspace.to_path_buf(),
        workspace_ok,
        shell,
        temp,
        temp_ok,
        notes,
        warnings,
    }
}

#[derive(Debug, Clone)]
pub struct Section {
    pub id: &'static str,
    pub owner: &'static str,
    pub text: String,
    pub tokens: u64,
    pub bytes: usize,
    pub volatility: &'static str,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub id: String,
    pub sections: Vec<Section>,
    pub text: String,
    pub tokens: u64,
    pub bytes: usize,
    pub env: Env,
}

impl Snapshot {
    /// Journal form: attribution and price, without the text (kept once, in the
    /// snapshot file, so the journal stays cheap to scan).
    pub fn to_json(&self) -> crate::json::Json {
        use crate::json::Json;
        Json::obj(vec![
            ("snapshotId", Json::from(self.id.as_str())),
            (
                "sections",
                Json::Arr(
                    self.sections
                        .iter()
                        .map(|s| {
                            Json::obj(vec![
                                ("id", Json::from(s.id)),
                                ("owner", Json::from(s.owner)),
                                ("tokens", Json::from(s.tokens)),
                                ("bytes", Json::from(s.bytes)),
                                ("volatility", Json::from(s.volatility)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("tokens", Json::from(self.tokens)),
            ("bytes", Json::from(self.bytes)),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct Message {
    pub role: &'static str,
    pub content: String,
}

impl Message {
    pub fn user(text: impl Into<String>) -> Message {
        Message {
            role: "user",
            content: text.into(),
        }
    }

    pub fn assistant(text: impl Into<String>) -> Message {
        Message {
            role: "assistant",
            content: text.into(),
        }
    }

    pub fn tool(name: &str, ok: bool, content: &str) -> Message {
        Message {
            role: "tool",
            content: format!(
                "[{}] {}: {}",
                name,
                if ok { "ok" } else { "error" },
                content
            ),
        }
    }

    pub fn note(text: impl Into<String>) -> Message {
        Message {
            role: "note",
            content: text.into(),
        }
    }

    fn render(&self) -> String {
        match self.role {
            "tool" => self.content.clone(),
            other => format!("{}: {}", other, self.content),
        }
    }
}

fn render_tools(tools: &[Tool]) -> String {
    let mut out = tools
        .iter()
        .map(|t| {
            let params = t
                .params
                .iter()
                .map(|(name, ty, required)| {
                    format!("{}: {}{}", name, ty, if *required { " (required)" } else { "" })
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "- {}({}) — {} [{}]",
                t.name,
                params,
                t.summary,
                if t.idempotent { "可重放" } else { "有副作用" }
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    // 外部 MCP 工具与本地插件：模型必须知道有哪些，否则调用只能瞎猜
    if let Ok(extra) = EXTRA_TOOLS.lock() {
        if !extra.is_empty() {
            out.push_str("\n\n外部工具（MCP 用 mcp_call，插件用 plugin_call；名字照抄冒号分隔的那串）：");
            for (name, desc) in extra.iter() {
                out.push_str(&format!("\n- {}（{}）", name, desc));
            }
        }
    }
    out
}

/// 启动时注入一次：MCP server 的工具清单
static EXTRA_TOOLS: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

pub fn set_extra_tools(list: Vec<(String, String)>) {
    if let Ok(mut guard) = EXTRA_TOOLS.lock() {
        *guard = list;
    }
}

/// 追加外部工具（MCP 等动态注册的，不计入内置工具表）
pub fn add_extra_tools(mut list: Vec<(String, String)>) {
    if let Ok(mut guard) = EXTRA_TOOLS.lock() {
        guard.append(&mut list);
    }
}

/// 启动时注入一次：调用方追加的系统指令（`--append-system-prompt`）
static EXTRA_SYSTEM: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn set_extra_system(text: &str) {
    let _ = EXTRA_SYSTEM.set(text.to_string());
}

pub fn build_snapshot(
    workspace: &Path,
    tools: &[Tool],
    history: &[Message],
    goal: Option<&str>,
    env: Option<Env>,
    skills_catalog: &str,
    loaded_skills: &[(String, String)],
    memory_text: &str,
) -> Snapshot {
    let env = env.unwrap_or_else(|| inspect_environment(workspace));
    let mut sections = vec![
        Section {
            id: "core",
            owner: "kernel",
            text: {
                // `--append-system-prompt`：调用方追加的系统指令（A3）。
                // 放在 core 里，每轮都生效，不依赖调用方自己拼历史。
                let mut text = CORE.to_string();
                if let Some(extra) = EXTRA_SYSTEM.get() {
                    if !extra.trim().is_empty() {
                        text.push_str("\n\n## 调用方追加的指令\n\n");
                        text.push_str(extra.trim());
                    }
                }
                text
            },
            tokens: 0,
            bytes: 0,
            volatility: "stable",
        },
        Section {
            id: "env",
            owner: "kernel",
            text: env.render(),
            tokens: 0,
            bytes: 0,
            volatility: "turn",
        },
        Section {
            id: "tools",
            owner: "tools",
            text: render_tools(tools),
            tokens: 0,
            bytes: 0,
            volatility: "session",
        },
    ];

    // 轻量代码索引：只注入“相关文件地图”，不把文件正文塞进上下文。
    // 索引不存在时 context() 返回空串，老工作区行为不变。
    let index_query = history
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.content.clone())
        .unwrap_or_default();
    let index_text = crate::index::context(workspace, &index_query, 12);
    if !index_text.is_empty() {
        sections.push(Section {
            id: "index",
            owner: "workspace",
            text: index_text,
            tokens: 0,
            bytes: 0,
            volatility: "turn",
        });
    }

    if !skills_catalog.is_empty() {
        sections.push(Section {
            id: "skills",
            owner: "skill",
            text: format!(
                "可用 skill（需要时用 skill 工具按名字加载正文，不要凭名字猜内容）：\n{}",
                skills_catalog
            ),
            tokens: 0,
            bytes: 0,
            volatility: "session",
        });
    }

    if !loaded_skills.is_empty() {
        let text = loaded_skills
            .iter()
            .map(|(name, body)| format!("### {}\n{}", name, body))
            .collect::<Vec<_>>()
            .join("\n\n");
        sections.push(Section {
            id: "skill-body",
            owner: "skill",
            text,
            tokens: 0,
            bytes: 0,
            volatility: "session",
        });
    }

    if let Some(goal) = goal {
        sections.push(Section {
            id: "goal",
            owner: "goal",
            text: goal.to_string(),
            tokens: 0,
            bytes: 0,
            volatility: "turn",
        });
    }

    // 记忆：每轮开始检索一次，命中才出现这一段。未命中时提示词逐字不变
    // （没有空段落，也没有 `memory` 段），这是负样本测试钉住的行为。
    if !memory_text.is_empty() {
        sections.push(Section {
            id: "memory",
            owner: "memory",
            text: memory_text.to_string(),
            tokens: 0,
            bytes: 0,
            volatility: "turn",
        });
    }

    if !history.is_empty() {
        sections.push(Section {
            id: "history",
            owner: "session",
            text: history.iter().map(Message::render).collect::<Vec<_>>().join("\n\n"),
            tokens: 0,
            bytes: 0,
            volatility: "step",
        });
    }

    let mut priced = Vec::with_capacity(sections.len());
    for mut section in sections {
        section.tokens = estimate_tokens(&section.text);
        section.bytes = section.text.len();
        priced.push(section);
    }

    let text = priced
        .iter()
        .map(|s| format!("<{}>\n{}\n</{}>", s.id, s.text, s.id))
        .collect::<Vec<_>>()
        .join("\n\n");

    Snapshot {
        id: sha256::hex(text.as_bytes())[..16].to_string(),
        tokens: estimate_tokens(&text),
        bytes: text.len(),
        sections: priced,
        text,
        env,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SectionDelta {
    pub id: String,
    pub change: &'static str,
    pub tokens: i64,
}

pub fn diff_snapshots(a: Option<&Snapshot>, b: &Snapshot) -> Vec<SectionDelta> {
    let mut out = Vec::new();
    let empty: Vec<Section> = Vec::new();
    let before = a.map(|s| &s.sections).unwrap_or(&empty);
    for s in &b.sections {
        match before.iter().find(|p| p.id == s.id) {
            None => out.push(SectionDelta {
                id: s.id.to_string(),
                change: "added",
                tokens: s.tokens as i64,
            }),
            Some(prev) if prev.bytes != s.bytes || prev.tokens != s.tokens => {
                out.push(SectionDelta {
                    id: s.id.to_string(),
                    change: "changed",
                    tokens: s.tokens as i64 - prev.tokens as i64,
                })
            }
            _ => {}
        }
    }
    for p in before {
        if !b.sections.iter().any(|s| s.id == p.id) {
            out.push(SectionDelta {
                id: p.id.to_string(),
                change: "removed",
                tokens: -(p.tokens as i64),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::registry;

    #[test]
    fn snapshot_is_deterministic_and_priced() {
        let ws = std::env::temp_dir();
        let tools = registry();
        let history = vec![Message::user("你好")];
        let a = build_snapshot(&ws, &tools, &history, None, None, "", &[], "");
        let b = build_snapshot(&ws, &tools, &history, None, None, "", &[], "");
        let meta_a: Vec<_> = a.sections.iter().map(|s| (s.id, s.bytes)).collect();
        let meta_b: Vec<_> = b.sections.iter().map(|s| (s.id, s.bytes)).collect();
        assert_eq!(meta_a, meta_b, "section sizes must be stable between builds");
        assert_eq!(a.id, b.id);
        assert!(a.tokens > 0);
        assert!(a.sections.iter().any(|s| s.id == "env"));
    }

    #[test]
    fn tool_message_does_not_silently_truncate_at_4k() {
        let body = "x".repeat(8_000);
        let m = Message::tool("fs_read", true, &body);
        assert!(
            m.content.contains(&body),
            "Message::tool 不能把 8KB 输出静默截成 4KB"
        );
    }

    #[test]
    fn missing_workspace_is_reported_not_hidden() {
        let ws = Path::new("Z:/definitely/not/here");
        let env = inspect_environment(ws);
        assert!(!env.workspace_ok);
        assert!(env.render().contains("⚠"));
    }

    #[test]
    fn diff_reports_added_and_changed() {
        let ws = std::env::temp_dir();
        let tools = registry();
        let a = build_snapshot(&ws, &tools, &[Message::user("a")], None, None, "", &[], "");
        let b = build_snapshot(&ws, &tools, &[Message::user("a"), Message::note("b")], None, None, "", &[], "");
        let d = diff_snapshots(Some(&a), &b);
        assert!(d.iter().any(|x| x.id == "history" && x.change == "changed"));
    }

    #[test]
    fn memory_section_only_appears_when_there_is_text() {
        let ws = std::env::temp_dir();
        let tools = registry();
        let without = build_snapshot(&ws, &tools, &[], None, None, "", &[], "");
        assert!(
            !without.sections.iter().any(|s| s.id == "memory"),
            "未命中时不能有空 memory 段（提示词必须逐字不变）"
        );
        let with = build_snapshot(
            &ws,
            &tools,
            &[],
            None,
            None,
            "",
            &[],
            "记忆（测试）：\n- [m-000000000000] fact workspace conf=1.00 hits=0 :: hello",
        );
        let section = with
            .sections
            .iter()
            .find(|s| s.id == "memory")
            .expect("命中时必须有 memory 段");
        assert!(section.tokens > 0);
        assert!(section.bytes > 0);
        assert!(with.text.contains("<memory>"));
        assert!(with.text.contains("hello"));
    }

    #[test]
    fn core_prompt_stays_generic() {
        assert!(
            !CORE.contains("标记区间") && !CORE.contains("cfg/条件编译"),
            "评测格式约束不应进入内核默认提示词: {}",
            CORE
        );
        assert!(CORE.contains("临时验证文件必须清理"));
        assert!(CORE.contains("不要只写「已完成」") == false);
    }

    #[test]
    #[cfg(windows)]
    fn windows_note_matches_the_real_shell() {
        // 回归：提示词曾声称 PowerShell 方言，但实际执行 cmd /C，
        // 导致 `echo $env:NAME` 静默输出字面量。
        let e = inspect_environment(&std::path::PathBuf::from("."));
        assert!(e.shell.contains("cmd"), "shell 应写明 cmd：{}", e.shell);
        let joined = e.notes.join("\n");
        assert!(
            !joined.contains("命令用 PowerShell 方言"),
            "不能再声称 PowerShell 方言：{}",
            joined
        );
        assert!(joined.contains("%NAME%"), "应给出 cmd 的环境变量写法");
    }
}
