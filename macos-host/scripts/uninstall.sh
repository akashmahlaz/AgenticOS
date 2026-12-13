#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
HOST_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
PLIST_PATH="$HOME/Library/LaunchAgents/com.agenticos.agenticd.plist"
LOG_DIR="$HOME/Library/Logs/AgenticOS"

echo "[AgenticOS] Stopping and removing launchd service..."
if [ -f "$PLIST_PATH" ]; then
    launchctl unload -w "$PLIST_PATH" 2>/dev/null || true
    rm -f "$PLIST_PATH"
fi

"$HOST_DIR/bin/agenticctl" kill 2>/dev/null || true
pkill -x agenticd 2>/dev/null || true

rm -rf /tmp/agenticos.sock /tmp/agenticos_state.mmap /tmp/agenticos_jit "$LOG_DIR"
make -C "$HOST_DIR" clean

echo "[AgenticOS] Completely uninstalled. No background daemons or runtime files remain."
echo "  (Optional: to remove source code too, delete $HOST_DIR)"
echo "  (Optional: if you disabled SIP, re-enable it in Recovery Mode with: csrutil enable)"
