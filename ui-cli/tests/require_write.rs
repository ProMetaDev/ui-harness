//! `ui run --require-write` 的端到端边界。
//!
//! 背景：0.3.1 复测里 30/40 个修改任务失败于"模型没写文件却 done / changed=0"，
//! F3 只覆盖"尝试写但失败"，覆盖不了"零写操作直接收工"。这里钉住三件事：
//! 默认不要求写、显式要求后零写收工退非零、真的写成功照常 done。

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use ui_core::journal::Journal;

fn temp_ws(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ui-require-write-{}-{}",
        std::process::id(),
        name
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(ws: &PathBuf, scenario: &PathBuf, extra: &[&str]) -> Output {
    let mut args = vec![
        "run",
        "--task",
        "修改文件",
        "--mock",
        scenario.to_str().unwrap(),
        "--workspace",
        ws.to_str().unwrap(),
        "--yes",
    ];
    args.extend_from_slice(extra);
    Command::new(env!("CARGO_BIN_EXE_ui"))
        .args(args)
        .output()
        .expect("spawn ui run")
}

fn last_reason(ws: &PathBuf) -> String {
    let journal = Journal::load(ws.join(".ui").join("journal.jsonl")).unwrap();
    journal
        .iter()
        .find(|event| event.str_at("kind") == Some("turn/end"))
        .and_then(|event| event.str_at("reason"))
        .unwrap_or("?")
        .to_string()
}

/// 模型两次都只给最终答案、一次工具都没调：显式要求写时退非零，
/// 且账上的结束原因是 `write_required`（不是 done）。
#[test]
fn require_write_without_any_write_exits_nonzero() {
    let ws = temp_ws("none");
    let scenario = ws.join("scenario.json");
    fs::write(
        &scenario,
        r#"{
          "model": "scripted",
          "steps": [
            { "content": "已经完成" },
            { "content": "真的完成" }
          ]
        }"#,
    )
    .unwrap();

    let out = run(&ws, &scenario, &["--require-write"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(last_reason(&ws), "write_required");
    let journal = Journal::load(ws.join(".ui").join("journal.jsonl")).unwrap();
    let stages: Vec<&str> = journal
        .iter()
        .filter(|event| event.str_at("kind") == Some("write/required"))
        .map(|event| event.str_at("stage").unwrap_or("?"))
        .collect();
    assert_eq!(stages, vec!["prompted", "unmet"]);
}

/// 同样的剧本，不显式要求写时保持旧行为：done、退 0。
#[test]
fn default_run_without_writes_still_exits_zero() {
    let ws = temp_ws("default");
    let scenario = ws.join("scenario.json");
    fs::write(
        &scenario,
        r#"{
          "model": "scripted",
          "steps": [{ "content": "没有什么要改的" }]
        }"#,
    )
    .unwrap();

    let out = run(&ws, &scenario, &[]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(last_reason(&ws), "done");
}

/// 真的写成功时，`--require-write` 不额外拦一次。
#[test]
fn require_write_is_satisfied_by_a_successful_write() {
    let ws = temp_ws("written");
    let scenario = ws.join("scenario.json");
    fs::write(
        &scenario,
        r#"{
          "model": "scripted",
          "steps": [
            {
              "content": "写入",
              "toolCalls": [{
                "name": "fs_write",
                "args": { "path": "answer.txt", "content": "ok\n" }
              }]
            },
            { "content": "完成" }
          ]
        }"#,
    )
    .unwrap();

    let out = run(&ws, &scenario, &["--require-write"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(last_reason(&ws), "done");
    assert_eq!(
        fs::read_to_string(ws.join("answer.txt")).unwrap(),
        "ok\n"
    );
}
