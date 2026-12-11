#!/usr/bin/env bash
set -euo pipefail
export UI_CHAT_STREAM="${UI_CHAT_STREAM:-0}"
export UI_CHAT_TIMEOUT_MS="${UI_CHAT_TIMEOUT_MS:-300000}"
exec /home/fairy/.nvm/versions/node/v22.23.3/bin/node \
  /mnt/x/dsh_ws/harness-v2/tools/chat_compat.mjs
