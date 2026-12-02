#!/usr/bin/env python3
"""Run Publish Release.command against a stand-in GitHub API and check what it
asks GitHub to do: the version it picks, the workflow inputs, and what it
tells Elijah. Runs on a Mac (it uses macOS's JavaScript and curl)."""

import http.server
import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
COMMAND = ROOT / "Publish Release.command"
REPO = "Artemis-AV/overlay-studio"
failures = 0


def check(label, ok, detail=""):
    global failures
    print(f"{'PASS' if ok else 'FAIL'}  {label}" + (f"  ({detail})" if detail else ""), flush=True)
    if not ok:
        failures += 1


class GitHub:
    def __init__(self, latest, main_version, fail_step=None):
        self.latest = latest
        self.main_version = main_version
        self.fail_step = fail_step
        self.published = {latest} if latest else set()
        self.runs = [{"id": 1, "created_at": "2026-01-01T00:00:00Z"}]
        self.dispatched = []
        self.polls = 0
        self.bad_auth = 0


def handler_for(gh):
    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        def reply(self, code, body=None, raw=False):
            data = b"" if body is None else (body.encode() if raw else json.dumps(body).encode())
            self.send_response(code)
            self.send_header("Content-Type", "text/plain" if raw else "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def authorized(self):
            if self.headers.get("Authorization") != "Bearer test-token":
                gh.bad_auth += 1
                self.reply(401, {"message": "Bad credentials"})
                return False
            return True

        def do_GET(self):  # noqa: N802
            if not self.authorized():
                return
            p = self.path
            base = f"/repos/{REPO}"
            if p == f"{base}/commits/main":
                return self.reply(200, {"sha": "abcdef1234567890", "commit": {"message": "Native rewrite\n\nDetails"}})
            if p == f"{base}/contents/app/Cargo.toml?ref=main":
                return self.reply(200, f'[package]\nname = "overlay-studio"\nversion = "{gh.main_version}"\n', raw=True)
            if p == f"{base}/releases/latest":
                return self.reply(200, {"tag_name": f"v{gh.latest}"}) if gh.latest else self.reply(404, {"message": "Not Found"})
            if p.startswith(f"{base}/releases/tags/v"):
                v = p.rsplit("/v", 1)[1]
                return self.reply(200, {"html_url": f"https://github.com/{REPO}/releases/tag/v{v}"}) if v in gh.published else self.reply(404, {"message": "Not Found"})
            if p.startswith(f"{base}/actions/workflows/release.yml/runs"):
                return self.reply(200, {"workflow_runs": gh.runs})
            if p == f"{base}/actions/runs/4242":
                gh.polls += 1
                done = gh.polls >= 3
                if done and not gh.fail_step:
                    gh.published.add(gh.dispatched[-1]["inputs"]["version"])
                return self.reply(200, {"status": "completed" if done else "in_progress", "conclusion": ("failure" if gh.fail_step else "success") if done else None})
            if p == f"{base}/actions/runs/4242/jobs":
                steps = [
                    {"name": "Test the engine, streaming, the reader and the scorebug", "status": "completed", "conclusion": "success"},
                    {"name": "Build the app", "status": "completed", "conclusion": "success"},
                    {"name": "Smoke test the app", "status": "completed" if gh.polls >= 2 else "in_progress", "conclusion": ("failure" if gh.fail_step else "success") if gh.polls >= 2 else None},
                    {"name": "Publish the release", "status": "queued", "conclusion": None},
                ]
                return self.reply(200, {"jobs": [{"steps": steps}]})
            self.reply(404, {"message": f"Not Found: {p}"})

        def do_POST(self):  # noqa: N802
            if not self.authorized():
                return
            body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))) or b"{}")
            if self.path == f"/repos/{REPO}/actions/workflows/release.yml/dispatches":
                gh.dispatched.append(body)
                gh.runs.insert(0, {"id": 4242, "created_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())})
                return self.reply(204)
            self.reply(404, {"message": "Not Found"})

    return Handler


def publish(gh, stdin="", env_extra=None):
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler_for(gh))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    env = dict(os.environ, OS_PUBLISH_API=f"http://127.0.0.1:{server.server_address[1]}", GITHUB_TOKEN="test-token", OS_PUBLISH_YES="1", OS_PUBLISH_POLL="1", TERM="dumb")
    env.update(env_extra or {})
    p = subprocess.run(["/bin/zsh", str(COMMAND)], input=stdin, capture_output=True, text=True, env=env, timeout=120)
    server.shutdown()
    return p


# Overlay Relay 1.2.0 is out; main says 2.0.0: Return picks 2.0.0.
gh = GitHub("1.2.0", "2.0.0")
p = publish(gh, stdin="\n")
check("First release of the rewrite: offers 2.0.0", "1) 2.0.0" in p.stdout, p.stdout[-600:])
check("First release: asks GitHub for 2.0.0", gh.dispatched and gh.dispatched[0] == {"ref": "main", "inputs": {"publish": "true", "version": "2.0.0"}}, gh.dispatched)
check("First release: reports progress", "Building the app" in p.stdout and "Testing the built app" in p.stdout, p.stdout[-600:])
check("First release: reports the release", "Published Overlay Studio 2.0.0" in p.stdout and p.returncode == 0, p.stdout[-400:])
check("Uses the token", gh.bad_auth == 0)

# 2.0.0 is out: the choices are the next fix, feature or big change.
gh = GitHub("2.0.0", "2.0.0")
p = publish(gh, stdin="2\n")
check("Next release: offers 2.0.1, 2.1.0 and 3.0.0", all(s in p.stdout for s in ("1) 2.0.1", "2) 2.1.0", "3) 3.0.0")), p.stdout[-600:])
check("Next release: 2 picks 2.1.0", gh.dispatched and gh.dispatched[0]["inputs"]["version"] == "2.1.0", gh.dispatched)

# Another version, typed in.
gh = GitHub("2.0.0", "2.0.0")
p = publish(gh, stdin="4\n2.5.0\n")
check("Another version: 2.5.0", gh.dispatched and gh.dispatched[0]["inputs"]["version"] == "2.5.0", (gh.dispatched, p.stdout[-300:]))

# Not newer than the latest: nothing happens.
gh = GitHub("2.0.0", "2.0.0")
p = publish(gh, env_extra={"OS_PUBLISH_VERSION": "2.0.0"})
check("An old version is refused", not gh.dispatched and "isn't newer" in p.stdout, p.stdout[-300:])

# The run fails: nothing is published, and it says where it stopped.
gh = GitHub("2.0.0", "2.0.0", fail_step="Smoke test the app")
p = publish(gh, stdin="1\n")
check("A failed run: says where and that nothing was published", "stopped at “Smoke test the app”" in p.stdout and "Nothing was published" in p.stdout and p.returncode == 1, p.stdout[-400:])

print(f"\n{failures} failed" if failures else "\nAll checks passed")
sys.exit(1 if failures else 0)
