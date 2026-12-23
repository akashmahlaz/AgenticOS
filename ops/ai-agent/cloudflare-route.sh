#!/usr/bin/env bash
# Add (or update) one public hostname on the existing AgenticOS Cloudflare Tunnel,
# keeping every other hostname it already serves, and point DNS at the tunnel.
# Prints the hostname on stdout.
# Needs: curl, jq, CLOUDFLARE_API_TOKEN, CLOUDFLARE_ACCOUNT_ID, CLOUDFLARE_ZONE_ID.
# Optional: ROUTE_HOST (default "ai-agent.<zone name>"), ROUTE_PORT (default 8090),
# TUNNEL_NAME (default "agenticos").
# API calls follow developers.cloudflare.com: tunnel configurations GET/PUT, DNS records.
set -euo pipefail
: "${CLOUDFLARE_API_TOKEN:?missing}" "${CLOUDFLARE_ACCOUNT_ID:?missing}" "${CLOUDFLARE_ZONE_ID:?missing}"
API=${CLOUDFLARE_API_BASE:-https://api.cloudflare.com/client/v4}
NAME=${TUNNEL_NAME:-agenticos}
PORT=${ROUTE_PORT:-8090}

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

ZONE_NAME=$(cf GET "/zones/$CLOUDFLARE_ZONE_ID" | jq -r '.result.name')
HOST=${ROUTE_HOST:-ai-agent.$ZONE_NAME}
SERVICE="http://localhost:$PORT"

TUNNEL_ID=$(cf GET "/accounts/$CLOUDFLARE_ACCOUNT_ID/cfd_tunnel?name=$NAME&is_deleted=false" | jq -r '.result[0].id // empty')
[[ -n "$TUNNEL_ID" ]] || { echo "Tunnel $NAME not found. Run the Deploy Linux engine workflow first." >&2; exit 1; }

# Keep every other hostname rule, put ours first, and the catch-all last.
CURRENT=$(cf GET "/accounts/$CLOUDFLARE_ACCOUNT_ID/cfd_tunnel/$TUNNEL_ID/configurations")
# Never take over a hostname the tunnel already sends somewhere else (the
# engine dashboard, for example).
TAKEN=$(jq -r --arg h "$HOST" --arg s "$SERVICE" '[.result.config.ingress // [] | .[] | select(.hostname == $h and .service != $s)] | length' <<<"$CURRENT")
[[ "$TAKEN" == "0" ]] || { echo "$HOST is already served by another service on this tunnel. Pick another name." >&2; exit 1; }
CONFIG=$(jq -c --arg h "$HOST" --arg s "$SERVICE" '
  [.result.config.ingress // [] | .[] | select(.hostname != null and .hostname != $h)] as $keep
  | {config: {ingress: ([{hostname: $h, service: $s, originRequest: {}}] + $keep + [{service: "http_status:404"}])}}' <<<"$CURRENT")
cf PUT "/accounts/$CLOUDFLARE_ACCOUNT_ID/cfd_tunnel/$TUNNEL_ID/configurations" "$CONFIG" >/dev/null

# DNS: create the CNAME, or leave it if it already points at this tunnel.
# Any other record on this name is never overwritten.
TARGET="$TUNNEL_ID.cfargotunnel.com"
EXISTING=$(cf GET "/zones/$CLOUDFLARE_ZONE_ID/dns_records?name=$HOST")
COUNT=$(jq '.result | length' <<<"$EXISTING")
if [[ "$COUNT" == "0" ]]; then
  cf POST "/zones/$CLOUDFLARE_ZONE_ID/dns_records" \
    "$(jq -nc --arg n "$HOST" --arg c "$TARGET" '{type: "CNAME", proxied: true, name: $n, content: $c}')" >/dev/null
elif [[ $(jq -r --arg c "$TARGET" '[.result[] | select(.type == "CNAME" and .content == $c)] | length' <<<"$EXISTING") != "$COUNT" ]]; then
  echo "$HOST already has a DNS record that points elsewhere. Pick another name with ROUTE_HOST." >&2
  exit 1
fi
echo "Routed $HOST -> $SERVICE" >&2
printf '%s\n' "$HOST"
