"""自测 require-write 接线：任务 schema → `ui run` argv → 报告口径。

为什么单独一个测试：`--require-write` 是内核兜底（见 docs/56）。如果 bench 只会在
taskVerify 里事后发现“没写文件也 done”，修改类任务就仍然可能被误判成功。这里用一个
假 ui 脚本，把真实 `run_task` 产生的 argv 与报告字段钉住：

  - `category=code-modification` 默认追加 `--require-write`，只读任务不追加；
  - `require_write: false` 能显式压掉 category 默认值，`true` 能显式开启；
  - 这个开关只进 `ui run` 的 argv，不进 provider 命令（UI_MODEL_CMD），也不写进
    报告的任务 key；
  - `reason=write_required`、以及“启用后 done 但快照零变化”都要明确归类为失败。

假 ui 只是脚本，不发网络请求，也不代表真实内核行为。
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench_repos as br  # noqa: E402

PROVIDER_CANARY = "PROVIDER_CMD_CANARY_DO_NOT_LEAK"

FAKE_UI = r'''#!/usr/bin/env python3
"""假 ui：按环境变量模拟 index/run/verify，并把 argv 记进日志。"""
import json
import os
import sys
from pathlib import Path


def arg(argv, name):
    if name in argv:
        i = argv.index(name)
        if i + 1 < len(argv):
            return argv[i + 1]
    return None


args = sys.argv[1:]
log = os.environ.get("FAKE_UI_ARGV_LOG")
if log:
    with open(log, "a", encoding="utf-8") as fh:
        fh.write(json.dumps({"argv": args,
                             "modelCmd": os.environ.get("UI_MODEL_CMD", "")},
                            ensure_ascii=False) + "\n")
if not args:
    sys.exit(2)
cmd, rest = args[0], args[1:]
if cmd == "--version":
    print("ui 0.0.0-fake (require-write capable)")
    sys.exit(0)
if cmd == "index":
    ws = Path(arg(rest, "--workspace") or ".")
    manifest = ws / ".ui" / "index" / "manifest.json"
    manifest.parent.mkdir(parents=True, exist_ok=True)
    manifest.write_text(json.dumps({"files": [{"path": "app.py", "lines": 3}]}),
                        encoding="utf-8")
    print(json.dumps({"files": 1, "symbols": 1, "reused": 0, "updated": 1, "removed": 0}))
    sys.exit(0)
if cmd == "run":
    ws = Path(arg(rest, "--workspace") or ".")
    journal = arg(rest, "--journal") or ".ui/fake.jsonl"
    result = arg(rest, "--result-file")
    strict = os.environ.get("FAKE_UI_STRICT", "1") == "1"
    wrote = os.environ.get("FAKE_UI_WRITE", "0") == "1"
    if wrote:
        target = ws / "app.py"
        target.write_text(target.read_text(encoding="utf-8") + "# touched\n",
                          encoding="utf-8")
    reason = os.environ.get("FAKE_UI_REASON") or "done"
    if strict and "--require-write" in rest and not wrote:
        # 模拟支持该开关的内核：没有成功写入就不许 done。
        reason = "write_required"
    jp = Path(journal)
    if not jp.is_absolute():
        jp = ws / jp
    jp.parent.mkdir(parents=True, exist_ok=True)
    events = [
        {"kind": "turn/start", "turn": 1},
        {"kind": "prompt/snapshot", "tokens": 12},
        {"kind": "tool/start", "tool": "fs_read"},
        {"kind": "turn/end", "reason": reason, "steps": 2, "toolCalls": 1},
    ]
    jp.write_text("".join(json.dumps(e, ensure_ascii=False) + "\n" for e in events),
                  encoding="utf-8")
    if result:
        rp = Path(result)
        rp.parent.mkdir(parents=True, exist_ok=True)
        rp.write_text("fake answer from scripted ui\n", encoding="utf-8")
    print("tok 12/100000 calls 1/100")
    sys.exit(0)
if cmd == "verify":
    print("哈希链完整")
    print("事件 4")
    print("轮次 1 工具调用 1")
    print("未完成 turn=false tools=0")
    sys.exit(0)
print("fake ui: unknown command %s" % cmd, file=sys.stderr)
sys.exit(2)
'''


def write_tasks(path, rows):
    path.write_text(json.dumps(rows, ensure_ascii=False), encoding="utf-8")
    return br.load_tasks(str(path))


def make_repo(root, name):
    repo = root / name
    repo.mkdir()
    (repo / "app.py").write_text("value = 1\n", encoding="utf-8")
    (repo / "README.md").write_text("# repo\n", encoding="utf-8")
    return repo


def run_case(ui, repo, out, task, write=False, strict=True, reason=None):
    """真的 spawn 假 ui 跑一次 run_task，返回 (报告行, argv 记录)。"""
    log = out / "argv.jsonl"
    overrides = {"FAKE_UI_ARGV_LOG": str(log),
                 "FAKE_UI_STRICT": "1" if strict else "0"}
    if write:
        overrides["FAKE_UI_WRITE"] = "1"
    if reason:
        overrides["FAKE_UI_REASON"] = reason
    saved = {key: os.environ.get(key) for key in overrides}
    try:
        os.environ.update(overrides)
        ctx = {
            "ui": str(ui),
            "timeout": 60,
            "provider_cmd": PROVIDER_CANARY,
            "mock": None,
            "provider": None,
            "out": out,
            "repo_slug": "repo",
            "attempts": 1,
        }
        row = br.run_task(None, repo, task, ctx, 1)
    finally:
        for key, value in saved.items():
            if value is None:
                os.environ.pop(key, None)
            else:
                os.environ[key] = value
    calls = [json.loads(line) for line in log.read_text(encoding="utf-8").splitlines()
             if line.strip()]
    return row, calls


def run_call(calls):
    matched = [call for call in calls if call["argv"][:1] == ["run"]]
    assert len(matched) == 1, calls
    return matched[0]


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    ui = root / "fake-ui"
    ui.write_text(FAKE_UI, encoding="utf-8")
    ui.chmod(0o755)

    # ---- 1. schema：category / require_write 的默认值与显式覆盖 ----
    loaded = write_tasks(root / "tasks-schema.json", [
        {"id": "modify", "prompt": "fix app.py", "category": "code-modification",
         "expect": {"changed": ["app.py"], "no_extra_changes": True}, "verify": "exit 0"},
        {"id": "read", "prompt": "explain app.py", "category": "read-only"},
        {"id": "modify-off", "prompt": "explain only", "category": "code-modification",
         "require_write": False},
        {"id": "read-on", "prompt": "write it", "require_write": True},
        {"id": "plain", "prompt": "hello"},
    ])
    tasks = {task["id"]: task for task in loaded}
    assert tasks["modify"]["require_write"] is True
    assert tasks["modify"]["require_write_source"] == "category"
    assert tasks["read"]["require_write"] is False
    assert tasks["read"]["require_write_source"] == "default"
    assert tasks["modify-off"]["require_write"] is False
    assert tasks["modify-off"]["require_write_source"] == "explicit"
    assert tasks["read-on"]["require_write"] is True
    assert tasks["read-on"]["require_write_source"] == "explicit"
    assert tasks["plain"]["require_write"] is False

    for bad, needle in [
        ({"id": "x", "prompt": "p", "require_write": "yes"}, "require_write"),
        ({"id": "y", "prompt": "p", "category": ""}, "category"),
        ({"id": "z", "prompt": "p", "category": 7}, "category"),
    ]:
        try:
            write_tasks(root / "tasks-bad.json", [bad])
        except br.Fatal as exc:
            assert needle in str(exc), exc
        else:
            raise AssertionError("非法任务字段必须被拒绝：%r" % bad)

    # ---- 2. code-modification：argv 带 --require-write，且不污染 provider ----
    row_modify, calls = run_case(ui, make_repo(root, "repo-modify"), root / "out-modify",
                                 tasks["modify"], write=True)
    assert row_modify["status"] == "success", row_modify.get("failureReasons")
    assert row_modify["requireWrite"] is True
    assert row_modify["run"]["requireWrite"] is True
    assert row_modify["run"]["writeRequirement"]["outcome"] == "written"
    assert row_modify["run"]["writeRequirement"]["source"] == "category"
    assert row_modify["changedCount"] >= 1
    modify_call = run_call(calls)
    assert "--require-write" in modify_call["argv"], modify_call
    assert modify_call["argv"].count("--require-write") == 1, modify_call
    # provider 命令原文不变：flag 只加在 ui run 自己的 argv 上
    assert modify_call["modelCmd"] == PROVIDER_CANARY, modify_call
    serialized = json.dumps(row_modify, ensure_ascii=False)
    assert PROVIDER_CANARY not in serialized
    assert "--require-write" not in serialized, "flag 不该作为报告字段/值出现"

    # ---- 3. 只读任务：argv 不带 flag，保持原行为 ----
    row_read, calls = run_case(ui, make_repo(root, "repo-read"), root / "out-read",
                               tasks["read"])
    assert row_read["status"] == "success", row_read.get("failureReasons")
    assert row_read["requireWrite"] is False
    assert row_read["run"]["requireWrite"] is False
    assert row_read["run"]["writeRequirement"]["outcome"] == "not_enforced"
    assert "--require-write" not in run_call(calls)["argv"]

    # ---- 4. require_write:false 显式覆盖 code-modification 的默认值 ----
    row_off, calls = run_case(ui, make_repo(root, "repo-off"), root / "out-off",
                              tasks["modify-off"])
    assert row_off["status"] == "success", row_off.get("failureReasons")
    assert row_off["requireWrite"] is False
    assert row_off["requireWriteSource"] == "explicit"
    assert row_off["run"]["writeRequirement"]["outcome"] == "not_enforced"
    assert "--require-write" not in run_call(calls)["argv"]

    # ---- 5. reason=write_required：明确归类，不计成功 ----
    row_wr, calls = run_case(ui, make_repo(root, "repo-wr"), root / "out-wr",
                             tasks["read-on"], strict=True)
    assert row_wr["status"] == "failed", row_wr
    assert row_wr["run"]["reason"] == "write_required"
    assert row_wr["run"]["writeRequirement"]["outcome"] == "write_required"
    assert row_wr["requireWriteSource"] == "explicit"
    assert any("write_required" in reason for reason in row_wr["failureReasons"])
    assert "--require-write" in run_call(calls)["argv"]

    # ---- 6. 启用后 done 但零变化：旧版 ui 不认这个 flag 时必须红灯 ----
    row_missing, calls = run_case(ui, make_repo(root, "repo-missing"), root / "out-missing",
                                  tasks["read-on"], strict=False)
    assert row_missing["status"] == "failed", row_missing
    assert row_missing["run"]["reason"] == "done"
    assert row_missing["run"]["writeRequirement"]["outcome"] == "missing_write"
    assert any("没有变化" in reason for reason in row_missing["failureReasons"])
    assert "--require-write" in run_call(calls)["argv"]

    # ---- 7. 报告：require-write 列、汇总计数、失败原因可读 ----
    report = {
        "generatedAt": "2026-12-01T00:00:00+00:00",
        "mode": "real",
        "dryRunReason": "",
        "model": {"kind": "external", "label": "fake-model"},
        "ui": {"bin": str(ui), "version": "ui 0.0.0-fake"},
        "inputs": {
            "repos": {"name": "repos.json", "sha256": "a" * 64, "bytes": 1},
            "tasks": {"name": "tasks.json", "sha256": "b" * 64, "bytes": 1},
        },
        "host": {"system": "Linux", "release": "x", "machine": "x86_64", "python": "3.8"},
        "limits": {"timeoutSec": 60, "attempts": 1},
        "repos": [{
            "name": "repo",
            "path": "/repo",
            "status": "ok",
            "tasks": [row_modify, row_read, row_off, row_wr, row_missing],
        }],
        "notes": [],
        "durationMs": 1,
    }
    br.write_report(report, root / "report")
    md = (root / "report" / "report.md").read_text(encoding="utf-8")
    assert "require-write" in md, md
    assert "write_required" in md, md
    assert "no-write" in md, md
    summary = report["summary"]["tasks"]
    assert summary["requireWrite"] == 3, summary  # modify / read-on / read-on
    assert summary["writeRequired"] == 1, summary
    assert summary["missingWrite"] == 1, summary
    assert PROVIDER_CANARY not in md

    # ---- 8. CLI 端到端：tasks.json → ui run argv → report.json / report.md ----
    cli_repo = make_repo(root, "repo-cli")
    cli_tasks = root / "tasks-cli.json"
    cli_tasks.write_text(json.dumps([
        {"id": "cli-modify", "prompt": "CLI_MODIFY", "category": "code-modification",
         "expect": {"changed": ["app.py"], "no_extra_changes": True}, "verify": "exit 0"},
        {"id": "cli-read", "prompt": "CLI_READ"},
    ], ensure_ascii=False), encoding="utf-8")
    cli_repos = root / "repos-cli.json"
    cli_repos.write_text(json.dumps(
        [{"name": "cli-repo", "path": str(cli_repo)}], ensure_ascii=False), encoding="utf-8")
    cli_log = root / "cli-argv.jsonl"
    env = dict(os.environ)
    env.update({"FAKE_UI_ARGV_LOG": str(cli_log), "FAKE_UI_WRITE": "1",
                "FAKE_UI_STRICT": "1"})
    cmd = [sys.executable, str(Path(br.__file__).resolve()),
           "--repos", str(cli_repos), "--tasks", str(cli_tasks),
           "--ui", str(ui), "--out", str(root / "out-cli"), "--timeout", "60",
           "--provider-cmd", PROVIDER_CANARY]
    proc = subprocess.run(cmd, cwd=str(Path(br.__file__).resolve().parent.parent),
                          env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          universal_newlines=True)
    assert proc.returncode == 0, (proc.returncode, proc.stdout[-2000:],
                                  proc.stderr[-4000:])
    cli_calls = [json.loads(line) for line in cli_log.read_text(encoding="utf-8").splitlines()
                 if line.strip()]
    by_prompt = {}
    for call in cli_calls:
        if call["argv"][:1] != ["run"]:
            continue
        prompt = call["argv"][call["argv"].index("--task") + 1]
        by_prompt[prompt] = call
    assert "--require-write" in by_prompt["CLI_MODIFY"]["argv"], by_prompt
    assert "--require-write" not in by_prompt["CLI_READ"]["argv"], by_prompt
    assert by_prompt["CLI_MODIFY"]["modelCmd"] == PROVIDER_CANARY, by_prompt
    cli_report = json.loads((root / "out-cli" / "report.json").read_text(encoding="utf-8"))
    cli_rows = {task["id"]: task for task in cli_report["repos"][0]["tasks"]}
    assert cli_rows["cli-modify"]["requireWrite"] is True
    assert cli_rows["cli-modify"]["run"]["writeRequirement"]["outcome"] == "written"
    assert cli_rows["cli-read"]["requireWrite"] is False
    assert cli_rows["cli-read"]["run"]["requireWrite"] is False
    assert cli_report["summary"]["tasks"]["requireWrite"] == 1
    cli_md = (root / "out-cli" / "report.md").read_text(encoding="utf-8")
    assert "require-write" in cli_md
    assert PROVIDER_CANARY not in cli_md

print("PASS bench require_write: modify 任务带 --require-write，只读/显式 false 不带，"
      "write_required 与零变化都归类为失败")
