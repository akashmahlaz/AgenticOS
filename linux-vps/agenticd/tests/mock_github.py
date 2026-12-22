#!/usr/bin/env python3
"""A stand-in for the parts of the GitHub API the aos GitHub agent uses.

argv: port, request log file, PEM file returned as the app's private key.
Every request is appended to the log as JSON so the test can check them.
"""
import base64
import json
import re
import subprocess
import sys
import tempfile
from http.server import BaseHTTPRequestHandler, HTTPServer

PORT = int(sys.argv[1])
LOG = sys.argv[2]
PEM = open(sys.argv[3]).read()
PULLS = {}


PUB = subprocess.run(["openssl", "rsa", "-in", sys.argv[3], "-pubout"], capture_output=True, check=True).stdout


def jwt_ok(auth):
    """RS256 JWT, iss = client id, at most ~10 minutes, signature checked with openssl."""
    try:
        tok = auth.split(" ", 1)[1]
        head, claims, sig = tok.split(".")
        pad = lambda s: s + "=" * (-len(s) % 4)
        h = json.loads(base64.urlsafe_b64decode(pad(head)))
        c = json.loads(base64.urlsafe_b64decode(pad(claims)))
        if not (h.get("alg") == "RS256" and c.get("iss") == "Iv1.test" and c["exp"] - c["iat"] <= 660):
            return False
        with tempfile.NamedTemporaryFile() as k, tempfile.NamedTemporaryFile() as sg, tempfile.NamedTemporaryFile() as msg:
            k.write(PUB); k.flush()
            sg.write(base64.urlsafe_b64decode(pad(sig))); sg.flush()
            msg.write(f"{head}.{claims}".encode()); msg.flush()
            r = subprocess.run(["openssl", "dgst", "-sha256", "-verify", k.name, "-signature", sg.name, msg.name], capture_output=True)
            return r.returncode == 0
    except Exception:
        return False


class H(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def send(self, obj, code=200, raw=None):
        b = raw.encode() if raw is not None else json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("content-type", "text/plain" if raw is not None else "application/json")
        self.send_header("content-length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def record(self, body):
        with open(LOG, "a") as f:
            f.write(json.dumps({"method": self.command, "path": self.path, "auth": self.headers.get("authorization", ""), "body": body}) + "\n")

    def body(self):
        n = int(self.headers.get("content-length") or 0)
        raw = self.rfile.read(n) if n else b""
        try:
            return json.loads(raw) if raw else None
        except Exception:
            return raw.decode(errors="replace")

    def do_GET(self):
        self.record(None)
        auth = self.headers.get("authorization", "")
        if m := re.fullmatch(r"/app/installations/(\d+)", self.path):
            if not jwt_ok(auth):
                return self.send({"message": "bad jwt"}, 401)
            return self.send({"id": int(m[1]), "account": {"login": "akash"}, "repository_selection": "selected"})
        if m := re.fullmatch(r"/repos/akash/demo/pulls/(\d+)", self.path):
            pr = PULLS.get(int(m[1]))
            return self.send(pr) if pr else self.send({"message": "not found"}, 404)
        if re.fullmatch(r"/repos/akash/demo/actions/jobs/\d+/logs", self.path):
            return self.send(None, raw="step 1\nTraceback (most recent call last):\nAssertionError: greet test failed\n")
        self.send({"message": "not found"}, 404)

    def do_POST(self):
        b = self.body()
        self.record(b)
        auth = self.headers.get("authorization", "")
        if re.fullmatch(r"/app-manifests/[A-Za-z0-9_-]+/conversions", self.path):
            return self.send({"id": 1, "slug": "aos-test", "client_id": "Iv1.test", "client_secret": "cs", "webhook_secret": "whsec",
                              "pem": PEM, "html_url": "https://github.com/apps/aos-test", "owner": {"login": "akash"}}, 201)
        if re.fullmatch(r"/app/installations/\d+/access_tokens", self.path):
            if not jwt_ok(auth):
                return self.send({"message": "bad jwt"}, 401)
            return self.send({"token": "ghs_test", "expires_at": "2099-01-01T00:00:00Z"}, 201)
        if auth != "Bearer ghs_test":
            return self.send({"message": "bad token"}, 401)
        if re.fullmatch(r"/repos/akash/demo/(issues|pulls)/comments/\d+/reactions", self.path):
            return self.send({"content": "eyes"}, 201)
        if re.fullmatch(r"/repos/akash/demo/issues/\d+/comments", self.path):
            return self.send({"id": 99}, 201)
        if self.path == "/repos/akash/demo/pulls":
            n = 8
            PULLS[n] = {"number": n, "head": {"ref": b["head"], "repo": {"full_name": "akash/demo"}}, "base": {"ref": b["base"]}}
            return self.send({"number": n, "html_url": f"https://github.com/akash/demo/pull/{n}"}, 201)
        self.send({"message": "not found"}, 404)


HTTPServer(("127.0.0.1", PORT), H).serve_forever()
