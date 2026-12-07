#!/usr/bin/env bash
set -euo pipefail
export UI_ASTRA_FILE=/mnt/x/dsh_ws/harness-v2/secrets/astra-gpt6.json
export UI_CHAT_STREAM="${UI_CHAT_STREAM:-0}"
export UI_CHAT_TIMEOUT_MS="${UI_CHAT_TIMEOUT_MS:-300000}"
export UI_CHAT_RETRIES="${UI_CHAT_RETRIES:-2}"
exec /home/fairy/.nvm/versions/node/v22.23.3/bin/node \
  /mnt/x/dsh_ws/harness-v2/tools/chat_compat.mjs
