#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
HOST_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
PLIST_DIR="$HOME/Library/LaunchAgents"
PLIST_PATH="$PLIST_DIR/com.agenticos.agenticd.plist"
LOG_DIR="$HOME/Library/Logs/AgenticOS"

echo "[AgenticOS] Building native macOS L1 binaries..."
make -C "$HOST_DIR" all

mkdir -p "$PLIST_DIR" "$LOG_DIR"

cat > "$PLIST_PATH" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.agenticos.agenticd</string>
    <key>ProgramArguments</key>
    <array>
        <string>$HOST_DIR/bin/agenticd</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>StandardOutPath</key>
    <string>$LOG_DIR/agenticd.out.log</string>
    <key>StandardErrorPath</key>
    <string>$LOG_DIR/agenticd.err.log</string>
</dict>
</plist>
EOF

launchctl unload "$PLIST_PATH" 2>/dev/null || true
launchctl load -w "$PLIST_PATH"

echo "[AgenticOS] Installed and started automatically via launchd."
echo "  Plist:  $PLIST_PATH"
echo "  Logs:   $LOG_DIR/agenticd.out.log"
echo "  Verify: $HOST_DIR/bin/agenticctl ping"
