#!/usr/bin/env bash
# Build agenticd from this folder and run it as a systemd service.
# Run on the Linux server: sudo ./scripts/install.sh
set -euo pipefail

if [[ $EUID -ne 0 ]]; then
  echo "Run as root: sudo $0" >&2
  exit 1
fi

cd "$(dirname "$0")/.."

for bin in git cargo; do
  if ! command -v "$bin" >/dev/null 2>&1; then
    echo "Missing $bin. Install it first (see README.md, Install)." >&2
    exit 1
  fi
done

cargo build --release --locked
install -m 0755 target/release/agenticd /usr/local/bin/agenticd
install -m 0755 target/release/agenticctl /usr/local/bin/agenticctl
install -m 0755 target/release/aos /usr/local/bin/aos
install -m 0644 packaging/agenticd.service /etc/systemd/system/agenticd.service

systemctl daemon-reload
systemctl enable agenticd.service
systemctl restart agenticd.service

for _ in $(seq 1 20); do
  [[ -s /var/lib/agenticos/admin.token ]] && break
  sleep 0.5
done

systemctl --no-pager --lines=5 status agenticd.service || true
echo
echo "agenticd is running on 127.0.0.1:7700."
echo "Web panel token: sudo agenticctl token"
