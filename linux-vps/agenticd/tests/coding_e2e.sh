#!/usr/bin/env bash
# The aos CLI end to end with the scripted mock: parallel read-only tools,
# repo map, hash-anchored reads, apply_patch, an undo point, compiler-error
# windows, history search, and `aos undo`.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bin="$here/../target/release/aos"
[ -x "$bin" ] || bin="$here/../target/debug/aos"
tmp="$(mktemp -d)"
port=$((20000 + RANDOM % 20000))
python3 "$here/mock_provider.py" "$port" "$tmp/requests.jsonl" >/dev/null 2>&1 &
mock=$!
trap 'kill $mock 2>/dev/null || true; rm -rf "$tmp"' EXIT
sleep 0.5

repo="$tmp/repo"; mkdir -p "$repo"; cd "$repo"
git init -q
printf "def greet(name):\n    return 'hi ' + name\n\ndef main():\n    print(greet('you'))\n" > app.py
printf "def broken(:\n    pass\n" > broken.py
git add -A && git -c user.name=t -c user.email=t@t commit -qm init

export AOS_HOME="$tmp/home" NO_COLOR=1
"$bin" provider set mock --kind openai --base-url "http://127.0.0.1:$port/v1" --model mock-1 >/dev/null
out="$("$bin" "CODE: make greet say hello")"
echo "$out" | sed 's/^/  | /'

grep -q "return 'hello ' + name" app.py || { echo "FAIL: patch not applied"; exit 1; }
[ "$(cat notes.md)" = "aos was here" ] || { echo "FAIL: added file"; exit 1; }
echo "$out" | grep -q "◆ Search \"greet\"" || { echo "FAIL: read-only tools did not run in parallel"; exit 1; }
echo "ok: three read-only tools ran in parallel, the patch applied, a file was added"

ev="$(ls "$AOS_HOME"/tasks/*.events.jsonl)"
python3 - "$ev" <<'PY'
import json, sys
ev = [json.loads(l) for l in open(sys.argv[1])]
kinds = [e["kind"] for e in ev]
fin = {e["data"]["name"]: e["data"] for e in ev if e["kind"] == "tool.finished"}
assert "checkpoint.saved" in kinds, kinds
assert "app.py" in fin["repo_map"]["output"] and "greet" in fin["repo_map"]["output"], fin["repo_map"]["output"]
assert "|def greet(name):" in fin["read_file"]["output"] and fin["read_file"]["output"].startswith("[app.py#"), fin["read_file"]["output"]
ch = fin["apply_patch"]["meta"]["changes"]
assert {c["path"] for c in ch} == {"app.py", "notes.md"}, ch
assert "+    return 'hello ' + name" in ch[0]["diff"], ch[0]["diff"]
assert fin["bash"]["is_error"] and "<diagnostics" in fin["bash"]["output"] and ">>>1:" in fin["bash"]["output"], fin["bash"]["output"]
assert "greet" in fin["search_history"]["output"], fin["search_history"]["output"]
print("ok: undo point saved, repo map, hash-anchored read, patch diff, compiler error window, history search")
PY

# The model saw no hidden prompt.
python3 - "$tmp/requests.jsonl" <<'PY'
import json, sys
for l in open(sys.argv[1]):
    b = json.loads(l)["body"]
    assert not any(m.get("role") == "system" for m in b["messages"]), "system prompt sent"
print("ok: no system prompt was sent")
PY

"$bin" undo --all >/dev/null
grep -q "return 'hi ' + name" app.py || { echo "FAIL: undo did not restore app.py"; exit 1; }
[ ! -e notes.md ] || { echo "FAIL: undo left notes.md"; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "FAIL: working tree not clean after undo"; git status --short; exit 1; }
echo "ok: aos undo --all put the folder back exactly"
echo PASS
