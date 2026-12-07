#!/usr/bin/env python3
"""Run corrected checks against small synthetic implementations."""
import os
import subprocess
import tempfile
from pathlib import Path

CHECKS = Path("/mnt/x/dsh_ws/ui-research/research/corrected-checks")
CASES = {
    "click-m01-shell_quote": ("src/click/_utils.py", '''# UI_RC_BENCH:click-m01-shell_quote:START
def ui_rc_shell_quote(value: str) -> str:
    if value == "":
        return "''"
    safe = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_@%+=:,./-"
    if all(c in safe for c in value):
        return value
    return "'" + value.replace("'", "'\\"'\\"'") + "'"
# UI_RC_BENCH:click-m01-shell_quote:END
'''),
    "flask-m03-constant_time_equal": ("src/flask/sessions.py", '''# UI_RC_BENCH:flask-m03-constant_time_equal:START
def ui_rc_constant_time_equal(left: bytes, right: bytes) -> bool:
    if len(left) != len(right):
        return False
    diff = 0
    for a, b in zip(left, right):
        diff |= a ^ b
    return diff == 0
# UI_RC_BENCH:flask-m03-constant_time_equal:END
'''),
    "requests-m02-auth_origin": ("src/requests/models.py", '''# UI_RC_BENCH:requests-m02-auth_origin:START
import urllib.parse

def ui_rc_auth_origin(url: str) -> tuple[str, str, int | None] | None:
    parsed = urllib.parse.urlsplit(url)
    scheme = parsed.scheme.lower()
    if scheme not in ("http", "https") or not parsed.hostname:
        return None
    if "@" in parsed.netloc:
        return None
    try:
        port = parsed.port
    except ValueError:
        return None
    if port is None:
        port = 80 if scheme == "http" else 443
    return (scheme, parsed.hostname.lower(), port)
# UI_RC_BENCH:requests-m02-auth_origin:END
'''),
}

for task, (target, body) in CASES.items():
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        p = root / target
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(body, encoding="utf-8")
        env = dict(os.environ, UI_RC_BENCH_ROOT=str(root))
        r = subprocess.run(["python3", str(CHECKS / (task + ".py"))],
                           env=env, capture_output=True, text=True)
        print(task, "rc=", r.returncode)
        print(r.stdout.strip() or r.stderr.strip()[-500:])
