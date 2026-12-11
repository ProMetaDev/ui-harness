#!/usr/bin/env bash
set -euo pipefail
WS=/home/fairy/grep-bug
rm -rf "$WS"
mkdir -p "$WS"
cat > "$WS/README.md" <<'EOF'
line1
line2
line3
line4
this project pins urllib3>=1.26,<3
EOF
cat > "$WS/task.txt" <<'EOF'
在 README.md 里搜 urllib3
EOF
cat > "$WS/scenario.json" <<'EOF'
{
  "model": "scripted-grep",
  "steps": [
    {
      "content": "grep README",
      "toolCalls": [
        { "name": "grep", "args": { "pattern": "urllib3", "path": "README.md" } }
      ]
    },
    { "content": "done" }
  ]
}
EOF
/home/fairy/ui-release040-target/release/ui run \
  --task-file "$WS/task.txt" \
  --workspace "$WS" \
  --mock "$WS/scenario.json" \
  --yes
