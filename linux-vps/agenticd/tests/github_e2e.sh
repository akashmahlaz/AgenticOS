#!/usr/bin/env bash
# The aos GitHub agent end to end, against stand-ins for GitHub, git and the model:
# manifest connect, install, a signed @aos comment that becomes a pushed branch and
# a pull request, refused unsigned deliveries, and a CI failure that gets a fix pushed.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bin="$here/../target/debug/agenticd"
[ -x "$here/../target/release/agenticd" ] && [ "$here/../target/release/agenticd" -nt "$here/../target/debug/agenticd" ] && bin="$here/../target/release/agenticd"
[ -x "$bin" ] || bin="$here/../target/debug/agenticd"
tmp="$(mktemp -d)"
gport=$((20000 + RANDOM % 10000)); mport=$((30000 + RANDOM % 10000)); aport=$((40000 + RANDOM % 10000))
openssl genrsa -traditional -out "$tmp/app.pem" 2048 2>/dev/null
python3 "$here/mock_github.py" "$gport" "$tmp/gh.jsonl" "$tmp/app.pem" & g=$!
python3 "$here/mock_provider.py" "$mport" "$tmp/model.jsonl" >/dev/null 2>&1 & m=$!
trap 'kill $g $m ${d:-} 2>/dev/null || true; rm -rf "$tmp"' EXIT

# A bare repository plays github.com/akash/demo.
mkdir -p "$tmp/git/akash" "$tmp/seed"; cd "$tmp/seed"; git init -q -b main
printf "def greet(name):\n    return 'hi ' + name\n" > app.py
printf "def broken(:\n    pass\n" > broken.py
git add -A; git -c user.name=t -c user.email=t@t commit -qm init
git clone -q --bare "$tmp/seed" "$tmp/git/akash/demo.git"

AOS_GITHUB_API="http://127.0.0.1:$gport" AOS_GITHUB_WEB="http://127.0.0.1:$gport" AOS_GITHUB_GIT="file://$tmp/git" \
AOS_PUBLIC_URL="https://aos.example.com" "$bin" --listen "127.0.0.1:$aport" --state "$tmp/state" >"$tmp/d.log" 2>&1 & d=$!
for _ in $(seq 50); do curl -sf "http://127.0.0.1:$aport/api/health" >/dev/null && break; sleep 0.1; done
T="$(cat "$tmp/state/admin.token")"; A=(-sS -H "authorization: Bearer $T" -H "content-type: application/json")
api="http://127.0.0.1:$aport"
curl "${A[@]}" -X PUT "$api/api/providers/mock" -d "{\"kind\":\"openai\",\"base_url\":\"http://127.0.0.1:$mport/v1\",\"default_model\":\"m1\"}" >/dev/null

# 1. Connect: the dashboard gets a manifest, GitHub sends the browser back with a code.
man="$(curl "${A[@]}" -X POST "$api/api/github/manifest" -d '{}')"
state="$(python3 -c 'import json,sys,urllib.parse as u; a=json.loads(sys.argv[1])["action"]; print(u.parse_qs(u.urlparse(a).query)["state"][0])' "$man")"
python3 -c 'import json,sys; m=json.loads(json.loads(sys.argv[1])["manifest"]); assert m["hook_attributes"]["url"]=="https://aos.example.com/api/github/webhook" and m["default_permissions"]["contents"]=="write", m' "$man"
bad="$(curl -s -o /dev/null -w '%{redirect_url}' "$api/api/github/callback?code=abc&state=wrong")"
[[ "$bad" == *"github=failed"* ]] || { echo "FAIL: wrong state accepted: $bad"; exit 1; }
# The wrong try used the pending state, so start again.
man="$(curl "${A[@]}" -X POST "$api/api/github/manifest" -d '{}')"
state="$(python3 -c 'import json,sys,urllib.parse as u; a=json.loads(sys.argv[1])["action"]; print(u.parse_qs(u.urlparse(a).query)["state"][0])' "$man")"
loc="$(curl -s -o /dev/null -w '%{redirect_url}' "$api/api/github/callback?code=abc&state=$state")"
[[ "$loc" == *"/apps/aos-test/installations/new" ]] || { echo "FAIL: callback went to $loc"; cat "$tmp/d.log"; exit 1; }
loc="$(curl -s -o /dev/null -w '%{redirect_url}' "$api/api/github/setup?installation_id=42&setup_action=install")"
[[ "$loc" == *"github=connected" ]] || { echo "FAIL: setup went to $loc"; cat "$tmp/d.log"; exit 1; }
view="$(curl "${A[@]}" "$api/api/github")"
python3 -c 'import json,sys; v=json.loads(sys.argv[1]); assert v["connected"] and v["installations"][0]["id"]==42 and "pem" not in json.dumps(v) and "whsec" not in json.dumps(v), v' "$view"
[ "$(stat -c %a "$tmp/state/github.json")" = "600" ] || { echo "FAIL: github.json is not 0600"; exit 1; }
echo "ok: one-click connect: manifest, code exchange, install recorded; keys never shown; wrong state refused"

sign() { python3 -c 'import hmac,hashlib,sys; print("sha256="+hmac.new(b"whsec", open(sys.argv[1],"rb").read(), hashlib.sha256).hexdigest())' "$1"; }
send() { curl -s -o /dev/null -w '%{http_code}' -X POST "$api/api/github/webhook" -H "x-github-event: $1" -H "x-hub-signature-256: $(sign "$2")" -H "content-type: application/json" --data-binary "@$2"; }

cat > "$tmp/comment.json" <<JSON
{"action":"created","installation":{"id":42},"repository":{"full_name":"akash/demo","default_branch":"main"},
 "sender":{"login":"akash","type":"User"},
 "issue":{"number":7,"title":"Greet should say hello","body":"It says hi."},
 "comment":{"id":555,"body":"@aos CODE: make greet say hello","author_association":"OWNER","user":{"login":"akash","type":"User"}}}
JSON
code="$(curl -s -o /dev/null -w '%{http_code}' -X POST "$api/api/github/webhook" -H "x-github-event: issue_comment" -H "x-hub-signature-256: sha256=00" --data-binary "@$tmp/comment.json")"
[ "$code" = "401" ] || { echo "FAIL: bad signature got $code"; exit 1; }
code="$(send issue_comment "$tmp/comment.json")"
[ "$code" = "202" ] || { echo "FAIL: signed delivery got $code"; exit 1; }
for _ in $(seq 150); do grep -q '"path": "/repos/akash/demo/pulls"' "$tmp/gh.jsonl" 2>/dev/null && break; sleep 0.2; done
grep -q '"path": "/repos/akash/demo/pulls"' "$tmp/gh.jsonl" || { echo "FAIL: no pull request opened"; cat "$tmp/d.log"; tail -5 "$tmp/gh.jsonl"; exit 1; }
sleep 0.5
branch="$(git --git-dir="$tmp/git/akash/demo.git" for-each-ref --format='%(refname:short)' refs/heads/aos/)"
[[ "$branch" == aos/issue-7-* ]] || { echo "FAIL: branch $branch"; exit 1; }
git --git-dir="$tmp/git/akash/demo.git" show "$branch:app.py" | grep -q "hello" || { echo "FAIL: change not pushed"; exit 1; }
author="$(git --git-dir="$tmp/git/akash/demo.git" log -1 --format='%an <%ae>' "$branch")"
[ "$author" = "aos-test[bot] <1+aos-test[bot]@users.noreply.github.com>" ] || { echo "FAIL: author $author"; exit 1; }
python3 - "$tmp/gh.jsonl" "$branch" <<'PY'
import json, sys
reqs = [json.loads(l) for l in open(sys.argv[1])]
paths = [r["path"] for r in reqs]
assert "/repos/akash/demo/issues/comments/555/reactions" in paths, paths
pr = next(r for r in reqs if r["path"] == "/repos/akash/demo/pulls")
assert pr["body"]["head"] == sys.argv[2] and pr["body"]["base"] == "main" and "For #7" in pr["body"]["body"], pr
c = [r for r in reqs if r["path"] == "/repos/akash/demo/issues/7/comments"]
assert c and "Opened https://github.com/akash/demo/pull/8" in c[-1]["body"]["body"], c
PY
grep -q "ghs_test" "$tmp/git/akash/demo.git/config" && { echo "FAIL: token in remote config"; exit 1; }
for f in "$tmp"/state/work/*/repo/.git/config; do grep -q "ghs_test" "$f" && { echo "FAIL: token left in clone config"; exit 1; }; done
echo "ok: @aos on an issue: reaction, clone, agent work, bot commit, branch pushed, PR opened, reply posted; no token left on disk"

cat > "$tmp/check.json" <<JSON
{"action":"completed","installation":{"id":42},"repository":{"full_name":"akash/demo"},"sender":{"login":"github-actions","type":"Bot"},
 "check_run":{"id":321,"name":"tests","conclusion":"failure","head_sha":"abc","details_url":"https://github.com/akash/demo/actions/runs/1/job/321",
  "app":{"slug":"github-actions"},"output":{"title":"tests failed","summary":"1 failed","text":""},
  "pull_requests":[{"number":8,"head":{"ref":"$branch"},"base":{"ref":"main"}}]}}
JSON
before="$(git --git-dir="$tmp/git/akash/demo.git" rev-parse "$branch")"
[ "$(send check_run "$tmp/check.json")" = "202" ]
for _ in $(seq 150); do [ "$(git --git-dir="$tmp/git/akash/demo.git" rev-parse "$branch")" != "$before" ] && break; sleep 0.2; done
[ "$(git --git-dir="$tmp/git/akash/demo.git" rev-parse "$branch")" != "$before" ] || { echo "FAIL: no CI fix pushed"; cat "$tmp/d.log"; exit 1; }
git --git-dir="$tmp/git/akash/demo.git" log -1 --format=%s "$branch" | grep -q "fix failing check"
grep -q '"/repos/akash/demo/actions/jobs/321/logs"' "$tmp/gh.jsonl"
grep -rq "AssertionError: greet test failed" "$tmp/state/tasks/" || { echo "FAIL: job log not given to the model"; exit 1; }
python3 -c 'import json,sys; s=json.load(open(sys.argv[1])); assert s["ci_fixes"]["akash/demo#8"]==1, s["ci_fixes"]' "$tmp/state/github.json"
echo "ok: a failed check on an aos branch: job log read, fix pushed to the PR branch, attempt counted"
if [[ -d "$here/../dashboard/node_modules" ]]; then
  ( cd "$here/../dashboard" && AGENTICD_GITHUB=1 AGENTICD_URL="$api" AGENTICD_TOKEN="$T" npx vitest run tests/connectors.test.tsx >/dev/null )
  echo "ok: the Connectors dialog shows the connected app and its installation"
fi
echo PASS
