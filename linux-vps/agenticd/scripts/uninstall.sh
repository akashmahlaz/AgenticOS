#!/usr/bin/env bash
# Stop and remove the agenticd service and binaries. Keeps /var/lib/agenticos
# (providers, keys, task logs) unless you pass --purge.
set -euo pipefail
if [[ $EUID -ne 0 ]]; then echo "Run as root: sudo $0" >&2; exit 1; fi
systemctl disable --now agenticd.service 2>/dev/null || true
rm -f /etc/systemd/system/agenticd.service /usr/local/bin/agenticd /usr/local/bin/agenticctl
systemctl daemon-reload
if [[ "${1:-}" == "--purge" ]]; then rm -rf /var/lib/agenticos; echo "Removed /var/lib/agenticos"; fi
echo "agenticd removed."
