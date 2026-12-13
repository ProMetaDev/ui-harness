use std::fs;
use std::path::PathBuf;
use std::process::Command;

use ui_core::journal::Journal;

fn temp_ws(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("ui-edit-recovery-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn an_unrecovered_edit_failure_exits_nonzero() {
    let ws = temp_ws("exit-code");
    fs::write(ws.join("file.txt"), "before\n").unwrap();
    let scenario = ws.join("scenario.json");
    fs::write(
        &scenario,
        r#"{
          "model": "scripted",
          "steps": [
            {
              "content": "尝试编辑",
              "toolCalls": [{
                "name": "fs_edit",
                "args": { "path": "file.txt", "old": "missing", "new": "after" }
              }]
            },
            { "content": "直接结束" },
            { "content": "仍然结束" }
          ]
        }"#,
    )
    .unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_ui"))
        .args([
            "run",
            "--task",
            "修改文件",
            "--mock",
            scenario.to_str().unwrap(),
            "--workspace",
            ws.to_str().unwrap(),
            "--yes",
        ])
        .output()
        .expect("spawn ui run");

    assert_eq!(out.status.code(), Some(1));
    assert_eq!(fs::read_to_string(ws.join("file.txt")).unwrap(), "before\n");
    let journal = Journal::load(ws.join(".ui").join("journal.jsonl")).unwrap();
    let end = journal
        .iter()
        .find(|event| event.str_at("kind") == Some("turn/end"))
        .expect("turn/end");
    assert_eq!(end.str_at("reason"), Some("write_failed"));
}
