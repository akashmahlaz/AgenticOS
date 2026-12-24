#!/usr/bin/env bash
# Run on the VM as root after a deploy: prints the preview's size, memory and
# speed, measured on the machine itself (loopback, so no tunnel in the way).
# A throwaway account is made for the signed-in test and deleted at the end.
set -uo pipefail
PORT=${OPERON_PORT:-8090}
B="http://127.0.0.1:$PORT"
command -v wrk >/dev/null || { apt-get install -yq wrk >/dev/null 2>&1 || (apt-get update -q >/dev/null && apt-get install -yq wrk >/dev/null); }
PID=$(systemctl show -p MainPID --value operon.service)
mem() { awk -v k="$1" '$1==k":" {printf "%.1f MB", $2/1024}' "/proc/$PID/status"; }
echo "== machine: $(nproc) CPU, $(awk '/MemTotal/ {printf "%.1f GB", $2/1048576}' /proc/meminfo) RAM, $(uname -m)"
echo "== binary: $(du -b /opt/operon/server | awk '{printf "%.1f MB", $1/1048576}')"
echo "== web build on disk: $(du -sb /opt/operon/web | awk '{printf "%.1f MB", $1/1048576}')"
sleep 5
echo "== memory idle: RSS $(mem VmRSS), threads $(awk '/Threads/ {print $2}' /proc/$PID/status)"

EMAIL="bench-$(date +%s)@operon.invalid"
PASS=$(head -c 24 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 20)Aa1!
TOKEN=$(curl -fsS -X POST "$B/auth/signup" -H 'content-type: application/json' \
  -d "{\"email\":\"$EMAIL\",\"password\":\"$PASS\"}" | python3 -c 'import json,sys; print(json.load(sys.stdin)["access_token"])' 2>/dev/null || true)
JS=$(ls /opt/operon/web/assets/*.js | head -1); JS=/assets/$(basename "$JS")

run() { # name, url, [header]
  local name=$1 url=$2; shift 2
  local out; out=$(wrk -t2 -c64 -d10s --latency "$@" "$url" 2>&1)
  local rps p50 p99
  rps=$(awk '/Requests\/sec/ {printf "%d", $2}' <<<"$out")
  p50=$(awk '$1=="50%" {print $2}' <<<"$out"); p99=$(awk '$1=="99%" {print $2}' <<<"$out")
  printf '%-34s %8s req/s   p50 %-8s p99 %s\n' "$name" "$rps" "$p50" "$p99"
}
echo "== speed (wrk, 2 threads, 64 connections, 10 s each)"
run "health (no database)" "$B/healthz"
run "ready (one database query)" "$B/readyz"
run "app page (index.html)" "$B/" -H 'accept-encoding: br, gzip'
run "app script (cached asset)" "$B$JS" -H 'accept-encoding: br, gzip'
[[ -n "$TOKEN" ]] && run "signed in: list chats (database)" "$B/agent/conversations" -H "authorization: Bearer $TOKEN"
echo "== memory after load: RSS $(mem VmRSS), peak $(mem VmHWM)"
sleep 10
echo "== memory 10 s later: RSS $(mem VmRSS)"
sudo -u postgres psql -q -d operon -c "delete from users where email = '$EMAIL'" >/dev/null 2>&1 || true
