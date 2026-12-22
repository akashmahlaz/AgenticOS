#!/usr/bin/env python3
"""A scripted stand-in for a model host, for testing agenticd without a real key.

Serves both wire formats:
  POST /v1/chat/completions  (OpenAI-compatible)
  POST /v1/messages          (Anthropic-compatible)

The script: list the repo, write a file, run git status, then finish.
A prompt containing SLEEP runs a long command instead, to test cancelling.
Every request body is appended to the log file given as argv[2], so a test can
check exactly what agenticd sent (for example, that no system prompt was added).
"""
import json
import sys
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8799
LOG = sys.argv[2] if len(sys.argv) > 2 else "/tmp/mock_requests.jsonl"
DELAY = float(sys.argv[3]) if len(sys.argv) > 3 else 0.0  # seconds per reply, to watch the live feed

SCRIPT = [
    ("bash", {"command": "ls && git log --oneline -1"}),
    ("write_file", {"path": "AGENTICOS_TEST.md", "content": "written by the agenticd end-to-end test\n"}),
    ("bash", {"command": "git status --short"}),
]
SLEEP_SCRIPT = [("bash", {"command": "sleep 300 & sleep 300; echo never"})]
# A prompt containing CODE runs the coding tools; each step is one model turn,
# and the first turn asks for three read-only tools at once.
CODE_STEPS = [
    [("search", {"query": "greet"}), ("repo_map", {"query": "greet name"}), ("find_files", {"query": "app"})],
    [("read_file", {"path": "app.py"})],
    [("apply_patch", {"patch": "*** Begin Patch\n*** Update File: app.py\n@@ def greet(name):\n-    return 'hi ' + name\n+    return 'hello ' + name\n*** Add File: notes.md\n+aos was here\n*** End Patch"})],
    [("bash", {"command": "python3 broken.py"})],
    [("search_history", {"query": "greet name"})],
]
FINAL = "Done: listed the repo, added AGENTICOS_TEST.md and checked git status."


class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def send(self, obj, code=200):
        b = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def do_POST(self):
        time.sleep(DELAY)
        body = json.loads(self.rfile.read(int(self.headers["content-length"])))
        with open(LOG, "a") as f:
            f.write(json.dumps({"path": self.path, "headers": {k.lower(): v for k, v in self.headers.items()}, "body": body}) + "\n")
        first = body["messages"][0] if body["messages"][0].get("role") == "user" else body["messages"][1]
        script = SLEEP_SCRIPT if "SLEEP" in str(first.get("content")) else SCRIPT
        if "CODE" in str(first.get("content")) and self.path.endswith("/chat/completions"):
            done = sum(1 for m in body["messages"] if m.get("role") == "assistant")
            if done < len(CODE_STEPS):
                calls = [{"id": f"call_{done}_{i}", "type": "function", "function": {"name": n, "arguments": json.dumps(a)}} for i, (n, a) in enumerate(CODE_STEPS[done])]
                msg = {"role": "assistant", "content": None, "reasoning_content": f"Code step {done + 1}.", "tool_calls": calls}
                return self.send({"choices": [{"index": 0, "message": msg, "finish_reason": "tool_calls"}], "usage": {"prompt_tokens": 200, "completion_tokens": 20, "prompt_tokens_details": {"cached_tokens": 150}}})
            return self.send({"choices": [{"index": 0, "message": {"role": "assistant", "content": "Changed greet to say hello."}, "finish_reason": "stop"}], "usage": {"prompt_tokens": 300, "completion_tokens": 10}})
        if self.path.endswith("/chat/completions"):
            done = sum(1 for m in body["messages"] if m.get("role") == "tool")
            if done < len(script):
                name, args = script[done]
                msg = {"role": "assistant", "content": None, "reasoning_content": f"Thinking about step {done + 1}: {name} is the right tool.", "tool_calls": [
                    {"id": f"call_{done}", "type": "function", "function": {"name": name, "arguments": json.dumps(args)}}]}
                return self.send({"choices": [{"index": 0, "message": msg, "finish_reason": "tool_calls"}], "usage": {"prompt_tokens": 120 * (done + 1), "completion_tokens": 30}})
            return self.send({"choices": [{"index": 0, "message": {"role": "assistant", "content": FINAL}, "finish_reason": "stop"}], "usage": {"prompt_tokens": 500, "completion_tokens": 25}})
        if self.path.endswith("/messages"):
            done = sum(1 for m in body["messages"] if m["role"] == "user" and isinstance(m["content"], list))
            if done < len(script):
                name, args = script[done]
                return self.send({"content": [
                    {"type": "thinking", "thinking": f"Thinking about step {done + 1}: {name} is the right tool.", "signature": "mock"},
                    {"type": "text", "text": f"Step {done + 1}: using {name}."},
                    {"type": "tool_use", "id": f"toolu_{done}", "name": name, "input": args}],
                    "stop_reason": "tool_use", "usage": {"input_tokens": 120 * (done + 1), "output_tokens": 30}})
            return self.send({"content": [{"type": "text", "text": FINAL}], "stop_reason": "end_turn", "usage": {"input_tokens": 500, "output_tokens": 25}})
        self.send({"error": "not found"}, 404)


HTTPServer(("127.0.0.1", PORT), H).serve_forever()
