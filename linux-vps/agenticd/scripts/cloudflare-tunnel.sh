#!/usr/bin/env bash
# Create or update a Cloudflare Tunnel that serves the agenticd dashboard on your
# domain, and print the tunnel's connector token on stdout (nothing else).
#
# Needs: curl, jq, and these environment variables:
#   CLOUDFLARE_API_TOKEN   token with Account > Cloudflare Tunnel > Edit and Zone > DNS > Edit
#   CLOUDFLARE_ACCOUNT_ID  your Cloudflare account ID
#   CLOUDFLARE_ZONE_ID     the zone ID of the domain
#   AGENTICOS_DOMAIN       the full hostname to serve on, for example os.example.com
#   TUNNEL_NAME            optional, default "agenticos"
#   AGENTICD_PORT          optional, default 7700
# API calls follow developers.cloudflare.com, "Create a tunnel (API)".
set -euo pipefail

: "${CLOUDFLARE_API_TOKEN:?missing}" "${CLOUDFLARE_ACCOUNT_ID:?missing}" "${CLOUDFLARE_ZONE_ID:?missing}" "${AGENTICOS_DOMAIN:?missing}"
NAME=${TUNNEL_NAME:-agenticos}
PORT=${AGENTICD_PORT:-7700}
API=${CLOUDFLARE_API_BASE:-https://api.cloudflare.com/client/v4}

cf() { # method path [json]
  local out
  if [[ $# -ge 3 ]]; then
    out=$(curl -sS --request "$1" "$API$2" --header "Authorization: Bearer $CLOUDFLARE_API_TOKEN" --json "$3")
  else
    out=$(curl -sS --request "$1" "$API$2" --header "Authorization: Bearer $CLOUDFLARE_API_TOKEN")
  fi
  if [[ $(jq -r '.success' <<<"$out") != "true" ]]; then
    echo "Cloudflare API $1 $2 failed: $(jq -c '.errors' <<<"$out" 2>/dev/null || echo "$out")" >&2
    exit 1
  fi
  printf '%s' "$out"
}

# 1. Find or create the tunnel (remotely managed).
TUNNEL_ID=$(cf GET "/accounts/$CLOUDFLARE_ACCOUNT_ID/cfd_tunnel?name=$NAME&is_deleted=false" | jq -r '.result[0].id // empty')
if [[ -z "$TUNNEL_ID" ]]; then
  TUNNEL_ID=$(cf POST "/accounts/$CLOUDFLARE_ACCOUNT_ID/cfd_tunnel" "$(jq -nc --arg n "$NAME" '{name: $n, config_src: "cloudflare"}')" | jq -r '.result.id')
  echo "Created tunnel $NAME" >&2
else
  echo "Using tunnel $NAME" >&2
fi

# 2. Route the hostname to the local dashboard, keep any other hostnames this
#    tunnel serves (for example the AI-Agent preview), and the catch-all last.
CURRENT=$(cf GET "/accounts/$CLOUDFLARE_ACCOUNT_ID/cfd_tunnel/$TUNNEL_ID/configurations")
cf PUT "/accounts/$CLOUDFLARE_ACCOUNT_ID/cfd_tunnel/$TUNNEL_ID/configurations" "$(jq -c --arg h "$AGENTICOS_DOMAIN" --arg s "http://localhost:$PORT" '
  [.result.config.ingress // [] | .[] | select(.hostname != null and .hostname != $h)] as $keep
  | {config: {ingress: ([{hostname: $h, service: $s, originRequest: {}}] + $keep + [{service: "http_status:404"}])}}' <<<"$CURRENT")" >/dev/null

# 3. Point the hostname at the tunnel (proxied CNAME).
TARGET="$TUNNEL_ID.cfargotunnel.com"
EXISTING=$(cf GET "/zones/$CLOUDFLARE_ZONE_ID/dns_records?name=$AGENTICOS_DOMAIN")
if [[ $(jq '[.result[] | select(.type != "CNAME")] | length' <<<"$EXISTING") != "0" ]]; then
  echo "$AGENTICOS_DOMAIN already has a non-CNAME DNS record. Remove it or pick another hostname." >&2
  exit 1
fi
RECORD=$(jq -nc --arg n "$AGENTICOS_DOMAIN" --arg c "$TARGET" '{type: "CNAME", proxied: true, name: $n, content: $c}')
RID=$(jq -r '.result[0].id // empty' <<<"$EXISTING")
if [[ -n "$RID" ]]; then
  cf PUT "/zones/$CLOUDFLARE_ZONE_ID/dns_records/$RID" "$RECORD" >/dev/null
else
  cf POST "/zones/$CLOUDFLARE_ZONE_ID/dns_records" "$RECORD" >/dev/null
fi
echo "DNS: $AGENTICOS_DOMAIN -> $TARGET" >&2

# 4. The connector token, for `cloudflared service install`.
cf GET "/accounts/$CLOUDFLARE_ACCOUNT_ID/cfd_tunnel/$TUNNEL_ID/token" | jq -r '.result'
