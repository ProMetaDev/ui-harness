"""自测任务级证据归档：脱敏 journal、changes.diff、清单指纹与 SHA256SUMS。

为什么单独一个测试：归档是"改好了能证明"的前提（docs/58 F5）。
它要同时满足三件事——留下可复盘的过程、不把密钥抄进证据、指纹和校验和
必须与磁盘一致（否则 `sha256sum -c` 就成了摆设）。
"""
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench_repos as br  # noqa: E402


def git(repo, *args):
    subprocess.run(["git", "-C", str(repo), "-c", "user.email=t@example.com",
                    "-c", "user.name=t", *args], check=True, env=br.git_env(),
                   stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    repo = root / "repo"
    repo.mkdir()

    journal = repo / ".ui" / "bench" / "01-t.jsonl"
    journal.parent.mkdir(parents=True)
    journal.write_text(
        '{"kind":"tool/start","args":{"api_key":"sk-ABCDEFGH12345678"}}\n'
        '{"kind":"tool/end","note":"password = hunter2secret"}\n',
        encoding="utf-8")

    git(repo, "init", "--quiet")
    (repo / "a.txt").write_text("old line\n", encoding="utf-8")
    git(repo, "add", "a.txt")
    git(repo, "commit", "--quiet", "-m", "base")

    (repo / "a.txt").write_text("api_key = abcdef123456\n", encoding="utf-8")
    (repo / "b.txt").write_text("inserted\nfunction f() {}\n", encoding="utf-8")
    changed = [{"path": "a.txt", "change": "modified"},
               {"path": "b.txt", "change": "added"}]

    out = root / "out"
    rel = "archive/repo/01-t/attempt-1"
    meta, problems = br.archive_task_evidence(repo, journal, changed,
                                              out / rel, rel)
    assert problems == [], problems
    assert meta["dir"] == rel
    assert meta["journal"]["archived"] and meta["journal"]["lines"] == 2
    assert meta["diff"]["archived"] and meta["diff"]["changedRows"] == 2

    # 1) journal 是脱敏副本：明文密钥不进证据，但 JSON 结构不被破坏
    archived = (out / rel / "journal.jsonl").read_text(encoding="utf-8")
    assert "sk-ABCDEFGH12345678" not in archived
    assert "hunter2secret" not in archived
    assert archived.count("\n") == 2
    assert json.loads(archived.splitlines()[0])["kind"] == "tool/start"

    # 2) diff 覆盖已跟踪改动 + 新增文件，并且同样脱敏
    diff = (out / rel / "changes.diff").read_text(encoding="utf-8")
    assert "# base: " in diff
    assert "-old line" in diff
    assert "+api_key = ***" in diff
    assert "abcdef123456" not in diff
    assert "+++ b/b.txt" in diff
    assert "+function f() {}" in diff

    # 3) journal 超上限时明确标 truncated，而不是悄悄少写
    saved = br.MAX_ARCHIVE_JOURNAL_BYTES
    br.MAX_ARCHIVE_JOURNAL_BYTES = 40
    try:
        meta2, problems2 = br.archive_task_evidence(
            repo, journal, changed, out / "archive" / "repo" / "02-t", "archive/repo/02-t")
    finally:
        br.MAX_ARCHIVE_JOURNAL_BYTES = saved
    assert problems2 == []
    assert meta2["journal"]["truncated"] is True
    assert meta2["journal"]["lines"] == 0  # 第一行就超过 40 字节

    # 4) 不是 git 仓库时退化成改动清单；没有 journal 时说明原因
    plain = root / "plain"
    plain.mkdir()
    (plain / "x.txt").write_text("x\n", encoding="utf-8")
    meta3, problems3 = br.archive_task_evidence(
        plain, plain / "missing.jsonl", [{"path": "x.txt", "change": "added"}],
        out / "archive" / "plain" / "01-t", "archive/plain/01-t")
    assert problems3 == []
    assert meta3["journal"] == {"archived": False, "redacted": True,
                                "reason": "本次 run 没有生成 journal"}
    text = (out / "archive" / "plain" / "01-t" / "changes.diff").read_text(encoding="utf-8")
    assert "不是 git 仓库" in text
    assert "added\tx.txt" in text

    # 5) run-manifest 记录每个归档文件的指纹；SHA256SUMS 与磁盘一致
    report = {
        "generatedAt": "2026-12-01T00:00:00+00:00",
        "mode": "real",
        "model": {"kind": "external", "label": "test"},
        "ui": {"bin": "ui", "version": "test"},
        "inputs": {"repos": {"name": "r", "sha256": "a" * 64, "bytes": 1},
                   "tasks": {"name": "t", "sha256": "b" * 64, "bytes": 1}},
        "host": {}, "limits": {}, "repos": [], "notes": [], "durationMs": 1,
    }
    # 调用方常把 runner 的 stdout/stderr 重定向到这里；写入尚未结束的文件不能进校验和，
    # 否则 `sha256sum -c` 必然对不上终态。
    (out / "stdout.txt").write_text("调用方重定向的输出还在继续写\n", encoding="utf-8")
    (out / "stderr.txt").write_text("同上\n", encoding="utf-8")
    br.write_report(report, out)
    manifest = json.loads((out / "run-manifest.json").read_text(encoding="utf-8"))
    assert manifest["archive"]["files"] == 8  # 3 + 3 + 2（plain 那次没有 journal）
    for name, row in manifest["files"].items():
        path = out / name
        assert path.is_file(), name
        assert sha256(path) == row["sha256"], name
    sums = (out / "SHA256SUMS").read_text(encoding="utf-8").splitlines()
    assert sums
    names = []
    for line in sums:
        digest, name = line.split("  ", 1)
        names.append(name)
        assert sha256(out / name) == digest, name
    assert any(line.endswith("  run-manifest.json") for line in sums)
    assert not any(line.endswith("  SHA256SUMS") for line in sums)
    # 校验和集合 = 清单里的文件 + 清单自身；调用方日志与任何新出现的文件都不在内。
    assert set(names) == set(manifest["files"]) | {"run-manifest.json"}
    assert "stdout.txt" not in names and "stderr.txt" not in names

print("PASS bench archive: journal/diff archived redacted, manifest and checksums agree")
