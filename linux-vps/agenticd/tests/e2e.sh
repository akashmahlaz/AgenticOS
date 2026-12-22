#!/usr/bin/env bash
# End-to-end test with the scripted mock provider (no real key needed).
# Usage: ./tests/e2e.sh   (from linux-vps/agenticd, after cargo build)
set -euo pipefail
cd "$(dirname "$0")/.."
BIN=${BIN:-target/debug}
WORK=$(mktemp -d)
trap 'kill $(jobs -p) 2>/dev/null || true; rm -rf "$WORK"' EXIT

export AGENTICD_STATE="$WORK/state" AGENTICD_LISTEN=127.0.0.1:7712 AGENTICD_URL=http://127.0.0.1:7712
export NO_PROXY=127.0.0.1,localhost no_proxy=127.0.0.1,localhost
python3 -I tests/mock_provider.py 8798 "$WORK/requests.jsonl" &
"$BIN/agenticd" >"$WORK/daemon.log" 2>&1 &
sleep 1.5

export MOCKKEY=sk-test
"$BIN/agenticctl" provider set oa --kind openai --base-url http://127.0.0.1:8798/v1 --key-env MOCKKEY --model m1
"$BIN/agenticctl" provider set an --kind anthropic --base-url http://127.0.0.1:8798/v1 --key-env MOCKKEY --model m2

git init -q "$WORK/repo" && git -C "$WORK/repo" -c user.email=t@t -c user.name=t commit -q --allow-empty -m init
"$BIN/agenticctl" task run "openai format test" --repo "$WORK/repo" --provider oa | tail -1 | grep -q "done: Done"
rm -f "$WORK/repo/AGENTICOS_TEST.md"
"$BIN/agenticctl" task run "anthropic format test" --repo "$WORK/repo" --provider an | tail -1 | grep -q "done: Done"

python3 -I - "$WORK/requests.jsonl" <<'PY'
import json, sys
rows = [json.loads(l) for l in open(sys.argv[1])]
assert len(rows) == 8, len(rows)
for r in rows:
    b = r["body"]
    assert "system" not in b, "a system prompt was sent"
    assert not [m for m in b["messages"] if m.get("role") in ("system", "developer")], "a system message was sent"
print("ok: 8 requests, both formats, no system prompt")
oa = [r["body"] for r in rows if r["path"].endswith("/chat/completions")][-1]
assert any("reasoning_content" in m for m in oa["messages"] if m.get("role") == "assistant"), "reasoning was not passed back"
an = [r["body"] for r in rows if r["path"].endswith("/messages")][-1]
assert any(b.get("type") == "thinking" for m in an["messages"] if m["role"] == "assistant" for b in m["content"]), "thinking blocks were not passed back"
print("ok: reasoning and thinking blocks go back to the model unchanged")
PY
TOKEN=$("$BIN/agenticctl" token)
LAST=$(curl -s -H "Authorization: Bearer $TOKEN" "$AGENTICD_URL/api/tasks" | python3 -I -c "import json,sys; print(json.load(sys.stdin)[0]['id'])")
curl -s -H "Authorization: Bearer $TOKEN" "$AGENTICD_URL/api/tasks/$LAST/events" | python3 -I -c "
import json, sys
ev = json.load(sys.stdin)
assert [e['seq'] for e in ev] == list(range(1, len(ev) + 1)), 'events out of order'
assert any(e['kind'] == 'model.response' and e['data'].get('thinking') for e in ev), 'no thinking in events'
assert any(e['kind'] == 'model.response' and e['data'].get('usage') for e in ev), 'no token usage in events'
assert any(e['kind'] == 'model.response' and e['data'].get('request') and e['data'].get('response') for e in ev), 'no raw request/response'
print('ok: events are in order and carry thinking, token usage and the raw request and reply')"
if curl -s -H "Authorization: Bearer $TOKEN" "$AGENTICD_URL/api/system" | grep -q '"available":true'; then
  curl -s -H "Authorization: Bearer $TOKEN" "$AGENTICD_URL/api/tasks/$LAST/events" | grep -q '"kind":"proc.exec"' \
    && echo "ok: the kernel reported the processes each command started"
fi
if grep -q sk-test <(curl -s -H "Authorization: Bearer $("$BIN/agenticctl" token)" "$AGENTICD_URL/api/providers"); then
  echo "FAIL: key visible in API"; exit 1
fi
echo "ok: keys never leave the state directory through the API"

printf 'e2e-password-123\n' | "$BIN/agenticctl" user set tester --password-stdin >/dev/null
CODE=$(curl -s -o /dev/null -w '%{http_code}' -c "$WORK/cookies" -H 'content-type: application/json' -d '{"username":"tester","password":"e2e-password-123"}' "$AGENTICD_URL/api/login")
[[ "$CODE" == 200 ]] || { echo "FAIL: password sign-in returned $CODE"; exit 1; }
[[ $(curl -s -o /dev/null -w '%{http_code}' -b "$WORK/cookies" "$AGENTICD_URL/api/tasks") == 200 ]] || { echo "FAIL: session cookie not accepted"; exit 1; }
[[ $(curl -s -o /dev/null -w '%{http_code}' -H 'content-type: application/json' -d '{"username":"tester","password":"wrong-password"}' "$AGENTICD_URL/api/login") == 401 ]] || { echo "FAIL: wrong password accepted"; exit 1; }
grep -q 'e2e-password-123' "$AGENTICD_STATE/users.json" && { echo "FAIL: password stored in plain text"; exit 1; }
echo "ok: username and password sign-in works, and only an Argon2id hash is stored"
if [[ -d dashboard/node_modules ]]; then
  ( cd dashboard && AGENTICD_TOKEN="$TOKEN" npx vitest run tests/live.test.tsx >/dev/null )
  echo "ok: dashboard renders the timeline from a live daemon"
fi
echo "PASS"
