#!/usr/bin/env bash
# Run one 4h48m chunk and package the resumable state.
set -eu
export UI_BIN=/tmp/soak/ui
export UI_SOAK_SECONDS=86400
export UI_SOAK_INTERVAL=10
export UI_SOAK_WS=/tmp/soak/ws
export UI_SOAK_LOG=/tmp/soak/soak.log
export UI_SOAK_STATE=/tmp/soak/state.json
if [ "${1:-}" = "resume" ]; then
  export UI_SOAK_RESUME=1
fi
timeout --signal=TERM 17280 bash /tmp/soak/tools/soak_long.sh || true
bash /tmp/soak/tools/soak_status.sh /tmp/soak/state.json || true
tar -C /tmp -czf /tmp/soak-state.tar.gz soak
