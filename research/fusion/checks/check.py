import json
import subprocess
import sys
from pathlib import Path

ws = Path(sys.argv[1])
fn_name = sys.argv[2]
fmt = (ws / "lib/format.js").read_text(encoding="utf-8") if (ws / "lib/format.js").exists() else ""
test = (ws / "test/format.test.js").read_text(encoding="utf-8") if (ws / "test/format.test.js").exists() else ""
readme = (ws / "README.md").read_text(encoding="utf-8") if (ws / "README.md").exists() else ""
quick = (ws / "docs/quickstart.md").read_text(encoding="utf-8") if (ws / "docs/quickstart.md").exists() else ""
checks = {
    "format_impl": fn_name in fmt and ("function" in fmt or "=>" in fmt),
    "format_export": "module.exports" in fmt,
    "test_file": fn_name in test and ("require" in test or "import" in test),
    "readme": "## Formatting" in readme and fn_name in readme,
    "quickstart": "## Formatting" in quick and fn_name in quick,
}
if (ws / "test/format.test.js").exists():
    r = subprocess.run(["node", "test/format.test.js"], cwd=ws, capture_output=True, text=True)
    checks["tests_pass"] = r.returncode == 0
    checks["test_output"] = (r.stdout + r.stderr)[-800:]
else:
    checks["tests_pass"] = False
print(json.dumps({"ok": all(v is True for k, v in checks.items() if k != "test_output"), "checks": checks}, ensure_ascii=False, indent=2))
