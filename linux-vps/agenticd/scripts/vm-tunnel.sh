#!/usr/bin/env bash
# Run on the VM as root, with the tunnel token on stdin: install cloudflared from
# Cloudflare's apt repository and run it as a service with that token.
# Steps follow developers.cloudflare.com (cloudflared install for Debian/Ubuntu,
# and `cloudflared service install <TUNNEL_TOKEN>`).
set -euo pipefail
read -r TOKEN
[[ -n "$TOKEN" ]] || { echo "no tunnel token on stdin" >&2; exit 1; }

if ! command -v cloudflared >/dev/null; then
  mkdir -p --mode=0755 /usr/share/keyrings
  curl -fsSL https://pkg.cloudflare.com/cloudflare-main.gpg | tee /usr/share/keyrings/cloudflare-main.gpg >/dev/null
  echo "deb [signed-by=/usr/share/keyrings/cloudflare-main.gpg] https://pkg.cloudflare.com/cloudflared any main" | tee /etc/apt/sources.list.d/cloudflared.list >/dev/null
  apt-get update -q && apt-get install -yq cloudflared
fi

# Reinstall the service so a new token always takes effect.
if systemctl list-unit-files cloudflared.service >/dev/null 2>&1 && systemctl cat cloudflared.service >/dev/null 2>&1; then
  cloudflared service uninstall >/dev/null 2>&1 || true
fi
cloudflared service install "$TOKEN"
systemctl --no-pager --lines=3 status cloudflared.service || true
