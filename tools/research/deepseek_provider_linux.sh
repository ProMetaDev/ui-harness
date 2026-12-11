#!/usr/bin/env bash
set -euo pipefail
export UI_ASTRA_FILE=/home/fairy/ui-v2/astra.json
export UI_CHAT_STREAM="${UI_CHAT_STREAM:-0}"
export UI_CHAT_TIMEOUT_MS="${UI_CHAT_TIMEOUT_MS:-300000}"
exec /home/fairy/.nvm/versions/node/v22.23.3/bin/node \
  /home/fairy/ui-v2/chat_compat.mjs
