#!/usr/bin/env python3
"""End-to-end checks of the built Mac app. The release workflow runs these on
a Mac before anything is published.

  1. Outputs: one feed with a web overlay (a local test page with transparency
     and both script- and CSS-driven animation) under the show's graphics
     (the scorebug, then a lower third taken and cleared, and one on CG 2
     that this output, on CG 1, doesn't show), sent to NDI, SRT and RTMP. A real NDI receiver, ffmpeg and an SRT receiver check sizes,
     colors, straight alpha on NDI, the background elsewhere, and that both
     animations move.
  2. Phone control: the API needs the key, changes the score and runs the show.
  3. Display output: the feed full screen on the (only) display, checked with
     a screenshot.
  4. The scoreboard reader: a video of a scoreboard, read in-app.
  5. The window: a screenshot, printed into the log as well.
  6. Updating from Overlay Relay 1.2.0 and from Overlay Studio 2.1.0: each
     one's updater checks and swap, then the app renames itself to Quiver and
     brings the old settings along.
  7. Quitting stops cleanly.

usage: smoke_test.py "path/to/Quiver.app" "path/to/Quiver-<v>-mac-arm64.zip"
Needs ffmpeg, srt-live-transmit, gh, and for NDI the NDI_LIB variable pointing
at a libndi with `pip install cyndilib numpy pillow` done.
"""

import base64
import http.server
import io
import json
import os
import plistlib
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
APP = Path(sys.argv[1]).resolve()
ZIP = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
INFO = plistlib.loads((APP / "Contents" / "Info.plist").read_bytes())
EXE = APP / "Contents" / "MacOS" / INFO["CFBundleExecutable"]
VERSION = INFO["CFBundleShortVersionString"]
BUNDLE_ID = INFO["CFBundleIdentifier"]
OUT = ROOT / "smoke"
OUT.mkdir(exist_ok=True)
NDI_LIB = os.environ.get("NDI_LIB", "")
PYTHON = os.environ.get("PYTHON", sys.executable)
REPO = os.environ.get("GITHUB_REPOSITORY", "Artemis-AV/overlay-studio")

failures = 0


def check(label, ok, detail=""):
    global failures
    print(f"{'PASS' if ok else 'FAIL'}  {label}" + (f"  ({detail})" if detail != "" else ""), flush=True)
    if not ok:
        failures += 1


def near(a, b, tol=16):
    return a is not None and len(a) >= len(b) and all(abs(x - y) <= tol for x, y in zip(a, b))


def free_port(udp=False):
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM if udp else socket.SOCK_STREAM)
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


def wait_for(fn, timeout, step=0.5):
    end = time.time() + timeout
    last = None
    while time.time() < end:
        try:
            last = fn()
            if last:
                return last
        except Exception as e:  # noqa: BLE001 - keep trying until the deadline
            last = None
            err = e
        time.sleep(step)
    return last


def run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, **kw)


def screenshot(name):
    path = OUT / f"{name}.png"
    run(["screencapture", "-x", str(path)])
    return path


def print_image(path, label, width=1024):
    """Put a screenshot in the log too (artifacts aren't always reachable)."""
    try:
        img = Image.open(path).convert("RGB")
        img.thumbnail((width, width))
        buf = io.BytesIO()
        img.save(buf, "JPEG", quality=70)
        data = base64.b64encode(buf.getvalue()).decode()
        print(f"BEGIN-IMAGE {label}")
        for i in range(0, len(data), 120):
            print(data[i : i + 120])
        print(f"END-IMAGE {label}", flush=True)
    except Exception as e:  # noqa: BLE001
        print(f"(couldn't print {label}: {e})")


def window_drag(app):
    """Drag the window by its top bar with the mouse, right and then back,
    as a person would. Synthetic drags in a virtual machine don't always
    move the window the whole way, so each must cover most of it.

    The drag starts on empty bar, 300 points in from the right edge, between
    the tabs and the status. The middle of the bar can be a tab when the
    window is small (CI's screen makes it 1024 wide), and a tab takes the
    click instead of dragging."""
    tool = OUT / "drag_window"
    built = run(["swiftc", "-O", str(ROOT / "scripts" / "smoke" / "drag_window.swift"), "-o", str(tool)], timeout=300)
    if built.returncode != 0:
        check("Window: drag tool builds", False, (built.stderr or built.stdout)[-300:])
        return
    results = []
    for dx in (150, -150):
        try:
            out = run([str(tool), str(app.proc.pid), "23", str(dx), "0", "-300"], timeout=60)
            res = json.loads(out.stdout.strip().splitlines()[-1])
        except Exception as e:  # noqa: BLE001
            res = {"error": str(e)[-300:]}
        before, after = res.get("before"), res.get("after")
        moved = after[0] - before[0] if before and after else 0
        res["ok"] = moved * dx > 0 and 0.4 * abs(dx) <= abs(moved) <= abs(dx) + 10 and abs(after[1] - before[1]) <= 10
        results.append(res)
    if not any(r["ok"] for r in results) and all(r.get("trusted") is False for r in results):
        # This Mac won't take mouse events from a script: check the page may
        # at least ask for drags.
        cap = json.loads((ROOT / "app" / "capabilities" / "default.json").read_text())
        check("Window: the top bar may drag the window", "core:window:allow-start-dragging" in cap["permissions"], "no mouse events allowed here, so only the permission was checked")
    else:
        check("Window: drags by its top bar, both ways", all(r["ok"] for r in results), results)


class Studio:
    """The app, started from its executable with its own settings folder."""

    def __init__(self, name, settings):
        self.name = name
        self.home = Path(tempfile.mkdtemp(prefix=f"quiver-{name}-"))
        (self.home / "settings.json").write_text(json.dumps(settings))
        env = dict(os.environ, QUIVER_HOME=str(self.home))
        if NDI_LIB:
            env["NDI_RUNTIME_DIR_V6"] = str(Path(NDI_LIB).parent)
        self.log = open(OUT / f"{name}.log", "w")
        self.proc = subprocess.Popen([str(EXE)], env=env, stdout=self.log, stderr=subprocess.STDOUT)
        self.port = settings["phone"]["port"]
        self.key = settings["phone"]["key"]

    def api(self, path, body=None, key=None, timeout=5):
        k = self.key if key is None else key
        url = f"http://127.0.0.1:{self.port}{path}{'&' if '?' in path else '?'}key={k}"
        data = json.dumps(body).encode() if body is not None else None
        req = urllib.request.Request(url, data=data, headers={"Content-Type": "application/json"})
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return json.load(r)

    def state(self):
        return self.api("/api/state")

    def act(self, action):
        return self.api("/api/action", action)

    def show(self, action):
        return self.api("/api/show", action)

    def ready(self, timeout=60):
        return wait_for(lambda: self.state(), timeout)

    def field(self, name):
        st = self.state()
        return next((f for f in st["scoreboard"]["fields"] if f.get("field") == name), {})

    def quit(self):
        """Quit like ⌘Q: outputs stop, settings are saved."""
        run(["osascript", "-e", f'tell application id "{BUNDLE_ID}" to quit'])
        try:
            self.proc.wait(20)
            return True
        except subprocess.TimeoutExpired:
            self.proc.kill()
            return False


def serve(directory):
    handler = lambda *a: http.server.SimpleHTTPRequestHandler(*a, directory=str(directory))  # noqa: E731
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    server.RequestHandlerClass.log_message = lambda *a: None
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server.server_address[1]


FFMPEG_SRT = any(line.strip() == "srt" for line in run(["ffmpeg", "-hide_banner", "-protocols"]).stdout.splitlines())


def grab(url, w, h, after=10):
    """One decoded frame (RGB) from a stream."""
    cmd = ["ffmpeg", "-hide_banner", "-loglevel", "error", "-rw_timeout", "15000000"]
    stdin = None
    slt = None
    if url.startswith("srt://") and not FFMPEG_SRT:
        port = url.split(":")[2].split("?")[0]
        slt = subprocess.Popen([os.environ.get("SRT_LIVE_TRANSMIT", "srt-live-transmit"), f"srt://127.0.0.1:{port}?mode=caller&latency=120", "file://con"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        stdin = slt.stdout
        cmd += ["-f", "mpegts", "-i", "pipe:0"]
    else:
        cmd += ["-i", url]
    cmd += ["-vf", f"select=gte(n\\,{after})", "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]
    try:
        p = subprocess.run(cmd, stdin=stdin, capture_output=True, timeout=60)
    finally:
        if slt:
            slt.kill()
    if len(p.stdout) != w * h * 3:
        raise RuntimeError(f"got {len(p.stdout)} bytes: {p.stderr.decode()[-300:]}")
    return p.stdout


def px(frame, w, x, y):
    i = (y * w + x) * 3
    return list(frame[i : i + 3])


def save_rgb(frame, w, h, name):
    Image.frombytes("RGB", (w, h), frame).save(OUT / f"{name}.png")


# ---- 1, 2. Outputs and phone control ------------------------------------------------------------


def outputs_test():
    page_port = serve(ROOT / "scripts" / "smoke")
    srt_port, rtmp_port, phone_port = free_port(True), free_port(), free_port()
    key = "0123456789abcdef01234567"
    feed = {
        "name": "Smoke", "width": 1280, "height": 720, "fps": "29.97",
        "layers": [
            {"kind": "web", "url": f"http://127.0.0.1:{page_port}/missing.html"},
            {"kind": "web", "url": f"http://127.0.0.1:{page_port}/testpage.html"},
            {"kind": "graphics"},
        ],
        "ndi": True, "srt": True, "srtPort": srt_port, "rtmp": True, "rtmpKey": "smoke", "background": "#00ff00",
    }
    settings = {"feeds": [feed], "rtmpPort": rtmp_port, "phone": {"enabled": True, "port": phone_port, "key": key}}
    app = Studio("outputs", settings)
    st = app.ready()
    check("App: starts and serves its state", bool(st), f"version {st and st.get('version')}")
    if not st:
        app.proc.kill()
        return
    try:
        app.api("/api/state", key="00000000000000000000beef")
        check("Phone control: a wrong key is refused", False)
    except urllib.error.HTTPError as e:
        check("Phone control: a wrong key is refused", e.code == 401, str(e.code))
    app.act({"type": "score", "team": "home", "delta": 3})
    app.act({"type": "on-air", "on": True})
    check("Phone control: buttons change the score", app.state()["scoreboard"]["display"]["home"]["score"] == "3")
    # The output's layers, in order: the missing page, the test page, the graphics.
    layer = lambda i: (app.state()["feeds"][0]["status"]["layers"] + [{}, {}, {}])[i].get("status", "")
    web = wait_for(lambda: layer(1) == "Showing", 30)
    check("Web overlay: the page loads", bool(web), json.dumps(app.state()["feeds"][0]["status"]["layers"]))
    gfx = wait_for(lambda: layer(2) == "Showing", 30)
    check("Graphics: the page loads", bool(gfx), json.dumps(app.state()["feeds"][0]["status"]["layers"]))
    # What's on air is by channel, then layer; outputs show CG 1 unless told otherwise.
    check("Graphics: the scorebug is on air", (app.state().get("show") or {}).get("live", {}).get("1", {}).get("scorebug", {}).get("template") == "basketball-bold",
          json.dumps((app.state().get("show") or {}).get("live")))
    missing = wait_for(lambda: next((l for f in app.state()["feeds"] for l in f["status"]["layers"] if "404" in l["status"]), None), 30)
    check("Web overlay: an error page stays off air and is tried again", bool(missing), json.dumps(app.state()["feeds"][0]["status"]["layers"]))
    time.sleep(2)

    # NDI: straight alpha, the page's colors, moving boxes, the scorebug on top.
    if NDI_LIB:
        rx = subprocess.Popen([PYTHON, str(ROOT / "scripts" / "smoke" / "ndi_receive.py"), "Smoke", "3", str(OUT / "ndi.png")], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        # How the feed keeps up while NDI is being received.
        seen = []
        feed_fps = []
        top = None
        while rx.poll() is None:
            try:
                st = app.state()["feeds"][0]["status"]
                if (st.get("ndi") or {}).get("watching"):
                    feed_fps.append(st["fps"])
                    if top is None:
                        # What keeps the runner busy while NDI goes out.
                        top = subprocess.Popen(["top", "-l", "2", "-s", "1", "-n", "8", "-o", "cpu", "-stats", "pid,command,cpu,th"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
                seen.append(f"{st['fps']:.1f} fps ({st.get('timing', '')}), {(st.get('ndi') or {}).get('watching')} watching")
            except Exception:  # noqa: BLE001
                pass
            time.sleep(0.5)
        out, err = rx.communicate()
        print("Feed while receiving NDI:\n  " + "\n  ".join(seen[-6:]), flush=True)
        if top is not None:
            try:
                sample = top.communicate(timeout=15)[0].rsplit("\nPID", 1)[-1]
                cores = subprocess.run(["sysctl", "-n", "hw.ncpu"], capture_output=True, text=True).stdout.strip()
                print(f"Busiest processes then ({cores} cores):\n  PID" + "\n  ".join(sample.rstrip().splitlines()), flush=True)
            except Exception as e:  # noqa: BLE001
                print(f"(no process sample: {e})")
        try:
            res = json.loads(out.strip().splitlines()[-1])
        except Exception:  # noqa: BLE001
            res = {}
        check("NDI: source found", res.get("found"), res.get("source", err[-300:]))
        if res.get("pixels"):
            pix = res["pixels"]
            check("NDI: 1280x720 BGRA at 30000/1001", res.get("width") == 1280 and res.get("height") == 720 and res.get("fourcc") == 0x41524742 and res.get("rate") == "30000/1001",
                  f"{res.get('width')}x{res.get('height')} fourcc={res.get('fourcc')} rate={res.get('rate')}")
            check("NDI: see-through is alpha 0", pix["transparent"][3] == 0, pix["transparent"])
            check("NDI: white is opaque white", near(pix["white"], [255, 255, 255, 255], 8), pix["white"])
            check("NDI: 50% red is straight alpha", near(pix["red50"], [255, 0, 0, 128], 12), pix["red50"])
            check("NDI: 25% green is straight alpha", near(pix["green25"], [0, 255, 0, 64], 14), pix["green25"])
            check("NDI: the scorebug is on top", pix["bar"][3] > 200, pix["bar"])
            check("NDI: script animation moves", None not in res["js"] and res["js"][0] != res["js"][1], res["js"])
            check("NDI: CSS animation moves", None not in res["css"] and res["css"][0] != res["css"][1], res["css"])
            # The runner's few cores also render the page and run the receiver,
            # so judge NDI against the rate the feed itself managed, by NDI's
            # own count of the frames that arrived (the receiving script's
            # loop can fall behind on the runner; that's not the sender).
            managed = sorted(feed_fps)[len(feed_fps) // 2] if feed_fps else 29.97
            got = res.get("ndi_frames") or {}
            delivered = res.get("delivered_fps", res.get("fps", 0))
            check("NDI: keeps up with the feed", delivered >= min(20, 0.7 * managed),
                  f"{delivered} fps arrived ({got.get('total')} frames, {got.get('dropped')} dropped; the script took {res.get('frames')} at {res.get('fps')} fps), feed at {managed:.1f} fps")
    else:
        print("SKIP  NDI (no NDI_LIB)")

    # SRT and RTMP: the same picture over the green background.
    for label, url in (("SRT", f"srt://127.0.0.1:{srt_port}?mode=caller&latency=120000"), ("RTMP", f"rtmp://127.0.0.1:{rtmp_port}/live/smoke")):
        try:
            f = grab(url, 1280, 720)
            save_rgb(f, 1280, 720, label.lower())
            check(f"{label}: see-through shows the background", near(px(f, 1280, 100, 450), [0, 255, 0], 24), px(f, 1280, 100, 450))
            check(f"{label}: white stays white", near(px(f, 1280, 140, 90), [255, 255, 255], 24), px(f, 1280, 140, 90))
            check(f"{label}: 50% red over green", near(px(f, 1280, 400, 90), [128, 128, 0], 28), px(f, 1280, 400, 90))
        except Exception as e:  # noqa: BLE001
            check(f"{label}: pull a frame", False, str(e)[:300])
    st = app.state()["feeds"][0]["status"]
    check("Status: outputs report in", st.get("srt", {}).get("ok") and st.get("rtmp", {}).get("ok"), json.dumps(st)[:400])

    # The show: a lower third into the rundown, taken, then cleared.
    srt = f"srt://127.0.0.1:{srt_port}?mode=caller&latency=120000"
    item = {"id": "smoke-lt", "template": "lower-third-name", "layer": "lower-third", "fields": {"name": "Smoke Test", "title": "Graphics check"}}
    try:
        app.show({"type": "save", "item": item, "list": "rundown"})
        app.show({"type": "take"})
        time.sleep(1.5)
        f = grab(srt, 1280, 720)
        save_rgb(f, 1280, 720, "lower-third")
        # At 1280x720: stage (900, 790) is the white name panel, (157, 830) the stripe in the home color (the lower third spans y 738 to 860).
        check("Graphics: a lower third goes on air", near(px(f, 1280, 600, 527), [249, 249, 249], 30), px(f, 1280, 600, 527))
        check("Graphics: its stripe is the home team's color", near(px(f, 1280, 104, 553), [0x90, 0x38, 0xa6], 45), px(f, 1280, 104, 553))
        # The Show tab with the scorebug and the lower third on air.
        run(["osascript", "-e", f'tell application id "{BUNDLE_ID}" to activate'])
        time.sleep(2)
        shot = screenshot("show")
        check("Window: Show tab screenshot saved", shot.exists() and shot.stat().st_size > 10000)
        print_image(shot, "show")
        app.show({"type": "clear", "layer": "lower-third"})
        time.sleep(1.5)
        f = grab(srt, 1280, 720)
        check("Graphics: cleared", near(px(f, 1280, 600, 527), [0, 255, 0], 30), px(f, 1280, 600, 527))
        # Channels: a lower third on CG 2 goes on air there, not on this output (which shows CG 1).
        app.show({"type": "save", "item": dict(item, id="smoke-cg2", channel=2), "list": "rundown"})
        app.show({"type": "take", "item": "smoke-cg2"})
        time.sleep(1.5)
        on2 = app.state()["show"]["live"].get("2", {}).get("lower-third", {}).get("id")
        f = grab(srt, 1280, 720)
        check("Channels: a CG 2 graphic is on air on CG 2 only", on2 == "smoke-cg2" and near(px(f, 1280, 600, 527), [0, 255, 0], 30), f"{on2}, {px(f, 1280, 600, 527)}")
        app.show({"type": "clear-all", "channel": 2})
    except Exception as e:  # noqa: BLE001
        check("Graphics: take and clear a lower third", False, str(e)[:300])

    # Off air: the bar goes. RTMP players start from the last keyframe, up to
    # 60 frames back (several seconds on a slow runner), so look past those.
    app.act({"type": "on-air", "on": False})
    time.sleep(3.5)
    try:
        f = grab(f"rtmp://127.0.0.1:{rtmp_port}/live/smoke", 1280, 720, after=75)
        check("Off air: the scorebug is gone", near(px(f, 1280, 600, 645), [0, 255, 0], 30), px(f, 1280, 600, 645))
    except Exception as e:  # noqa: BLE001
        check("Off air: pull a frame", False, str(e)[:300])

    # The window, for a look (the display test below covers the screen).
    run(["osascript", "-e", f'tell application id "{BUNDLE_ID}" to activate'])
    time.sleep(2)
    shot = screenshot("window")
    check("Window: screenshot saved", shot.exists() and shot.stat().st_size > 10000)
    print_image(shot, "window")
    window_drag(app)
    check("Quit: stops cleanly", app.quit())
    saved = json.loads((app.home / "settings.json").read_text())
    check("Quit: settings saved", saved["scoreboard"]["manual"]["homeScore"] == 3, saved["scoreboard"]["manual"])


# ---- 3. Display output --------------------------------------------------------------------------


def display_test():
    page_port = serve(ROOT / "scripts" / "smoke")
    phone_port = free_port()
    feed = {
        "name": "Screen", "width": 1280, "height": 720, "fps": "30",
        "layers": [{"kind": "web", "url": f"http://127.0.0.1:{page_port}/testpage.html"}],
        "ndi": False, "display": True, "displayScreen": "main", "background": "#00b140",
    }
    app = Studio("display", {"feeds": [feed], "phone": {"enabled": True, "port": phone_port, "key": "fedcba9876543210fedcba98"}})
    if not app.ready():
        check("Display: app starts", False)
        app.proc.kill()
        return
    wait_for(lambda: next((l for f in app.state()["feeds"] for l in f["status"]["layers"] if l["status"] == "Showing"), None), 30)
    time.sleep(2)
    st = app.state()["feeds"][0]["status"]
    check("Display: output open", (st.get("display") or {}).get("ok"), json.dumps(st.get("display")))
    shot = screenshot("display")
    img = Image.open(shot).convert("RGB")
    sw, sh = img.size
    # The 16:9 picture is fitted into the screen.
    k = min(sw / 1280, sh / 720)
    ox, oy = (sw - 1280 * k) / 2, (sh - 720 * k) / 2
    at = lambda x, y: list(img.getpixel((int(ox + x * k), int(oy + y * k))))  # noqa: E731
    check("Display: background is chroma green", near(at(100, 450), [0, 177, 64], 30), at(100, 450))
    check("Display: the page's white box", near(at(140, 90), [255, 255, 255], 30), at(140, 90))
    print_image(shot, "display", 800)
    app.quit()


# ---- 4. The scoreboard reader -------------------------------------------------------------------

SEG = {"0": 0b1111110, "1": 0b0110000, "2": 0b1101101, "3": 0b1111001, "4": 0b0110011, "5": 0b1011011, "6": 0b1011111, "7": 0b1110000, "8": 0b1111111, "9": 0b1111011}


def draw_segments(d, text, x, y, h, color):
    cx = x
    for ch in text:
        if ch == ":":
            dot = 0.13 * h
            for fy in (0.3, 0.7):
                d.rectangle([cx + 0.06 * h, y + fy * h - dot / 2, cx + 0.06 * h + dot, y + fy * h + dot / 2], fill=color)
            cx += 0.3 * h
            continue
        w, t, gap, half = 0.55 * h, 0.13 * h, 0.03 * h, h / 2
        rects = [
            (cx + t / 2 + gap, y, w - t - 2 * gap, t), (cx + w - t, y + t / 2 + gap, t, half - t / 2 - 2 * gap), (cx + w - t, y + half + gap, t, half - t / 2 - 2 * gap),
            (cx + t / 2 + gap, y + h - t, w - t - 2 * gap, t), (cx, y + half + gap, t, half - t / 2 - 2 * gap), (cx, y + t / 2 + gap, t, half - t / 2 - 2 * gap),
            (cx + t / 2 + gap, y + half - t / 2, w - t - 2 * gap, t),
        ]
        for i, (rx, ry, rw, rh) in enumerate(rects):
            if SEG.get(ch, 0) & (1 << (6 - i)):
                d.rectangle([rx, ry, rx + rw, ry + rh], fill=color)
        cx += 0.75 * h


def reader_test():
    tmp = Path(tempfile.mkdtemp(prefix="os-reader-"))
    board = Image.new("RGB", (1280, 720), (18, 18, 22))
    d = ImageDraw.Draw(board)
    red = (255, 40, 25)
    draw_segments(d, "47", 100, 300, 160, red)
    draw_segments(d, "39", 900, 300, 160, red)
    draw_segments(d, "5:58", 420, 60, 140, red)
    try:
        font = ImageFont.load_default(size=90)
    except TypeError:
        font = ImageFont.load_default()
    d.text((560, 560), "3RD", fill=(255, 255, 255), font=font)
    board.save(tmp / "board.png")
    board.save(OUT / "reader-board.png")
    video = tmp / "board.mp4"
    for enc in (["-c:v", "h264_videotoolbox", "-b:v", "6M"], ["-c:v", "libx264", "-preset", "fast"]):
        p = run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-y", "-loop", "1", "-i", str(tmp / "board.png"), "-t", "6", "-r", "30", *enc, "-pix_fmt", "yuv420p", str(video)])
        if p.returncode == 0:
            break
    check("Reader: test video made", video.exists(), p.stderr[-200:])
    box = lambda x, y, w, h, **kw: {"x": x / 1280, "y": y / 720, "w": w / 1280, "h": h / 720, "style": "segments", **kw}  # noqa: E731
    reader = {
        "enabled": True, "kind": "file", "path": str(video), "rate": 10,
        "boxes": [
            {"field": "homeScore", **box(70, 270, 290, 220)},
            {"field": "awayScore", **box(870, 270, 290, 220)},
            {"field": "clock", **box(390, 30, 410, 200)},
            {"field": "period", **box(530, 540, 260, 150, style="text")},
        ],
    }
    phone_port = free_port()
    app = Studio("reader", {"feeds": [], "reader": reader, "phone": {"enabled": True, "port": phone_port, "key": "aaaabbbbccccddddeeeeffff"}})
    if not app.ready():
        check("Reader: app starts", False)
        app.proc.kill()
        return
    want = {"homeScore": "47", "awayScore": "39", "clock": "5:58", "period": "3rd"}
    got = wait_for(lambda: all(app.field(k).get("value") == v and app.field(k).get("source") == "reader" for k, v in want.items()) and True, 30)
    fields = {k: (app.field(k).get("value"), app.field(k).get("source"), app.field(k).get("raw")) for k in want}
    check("Reader: reads the seven-segment numbers", all(fields[k][0] == want[k] and fields[k][1] == "reader" for k in ("homeScore", "awayScore", "clock")), fields)
    check("Reader: reads printed text", fields["period"][0] == "3rd", fields["period"])
    st = app.state().get("reader") or {}
    check("Reader: status", st.get("running") and not st.get("error"), json.dumps(st))
    del got
    app.quit()


# ---- 6. Updating from Overlay Relay 1.2.0 and Overlay Studio 2.1.0 ------------------------------


def plist_value(app, key):
    return plistlib.loads((app / "Contents" / "Info.plist").read_bytes()).get(key)


def upgrade_from(tag, old_name, folder, write_old_settings, imported):
    """Install this build over an earlier release the way that release's
    updater does, and check that it renames itself and keeps the settings."""
    label = f"Upgrade from {tag}"
    tmp = Path(tempfile.mkdtemp(prefix="quiver-upgrade-"))
    apps = tmp / "Applications"
    apps.mkdir()
    p = run(["gh", "release", "download", tag, "--repo", REPO, "--pattern", "*-mac-arm64.zip", "--dir", str(tmp)])
    old_zip = next(tmp.glob("*.zip"), None)
    check(f"{label}: downloaded", old_zip is not None, p.stderr[-200:])
    if not old_zip:
        return
    run(["ditto", "-x", "-k", str(old_zip), str(apps)])
    old_app = apps / old_name
    check(f"{label}: it's {old_name}", old_app.exists(), [x.name for x in apps.iterdir()])
    if not old_app.exists():
        return

    # What the earlier updaters check before they install anything: a file
    # ending in -mac-arm64.zip holding an app (any name) with the same bundle
    # id, the release's version and a valid signature.
    check(f"{label}: the download's name suits its updater", ZIP.name.endswith("-mac-arm64.zip"), ZIP.name)
    unpacked = tmp / "unpacked"
    unpacked.mkdir()
    run(["ditto", "-x", "-k", str(ZIP), str(unpacked)])
    new_app = next(unpacked.glob("*.app"))
    check(f"{label}: the zip holds Quiver.app", new_app.name == "Quiver.app", new_app.name)
    check(f"{label}: same bundle id", plist_value(new_app, "CFBundleIdentifier") == plist_value(old_app, "CFBundleIdentifier"),
          f"{plist_value(new_app, 'CFBundleIdentifier')} vs {plist_value(old_app, 'CFBundleIdentifier')}")
    check(f"{label}: version matches the release", plist_value(new_app, "CFBundleShortVersionString") == VERSION, plist_value(new_app, "CFBundleShortVersionString"))
    sig = run(["codesign", "--verify", "--deep", "--strict", str(new_app)])
    check(f"{label}: signature passes its check", sig.returncode == 0, sig.stderr.strip()[-300:])

    # The earlier app's settings in a fresh home folder.
    home = tmp / "home"
    support = home / "Library" / "Application Support"
    old_data = support / folder
    old_data.mkdir(parents=True)
    phone_port, rtmp_port = free_port(), free_port()
    key = "a1b2c3d4e5f6a7b8c9d0e1f2"
    write_old_settings(old_data, phone_port, rtmp_port, key)

    # The earlier install script: swap the bundle in place, reopen it.
    backup = apps / f".{old_name}.previous"
    old_app.rename(backup)
    shutil.move(str(new_app), str(old_app))
    shutil.rmtree(backup)
    run(["xattr", "-dr", "com.apple.quarantine", str(old_app)])
    run(["open", "--env", f"HOME={home}", str(old_app), "--args", "--updated"])

    renamed = apps / "Quiver.app"
    moved = wait_for(lambda: renamed.exists() and not old_app.exists(), 30)
    check(f"{label}: renamed itself to Quiver.app", bool(moved), [x.name for x in apps.iterdir()])

    def state():
        url = f"http://127.0.0.1:{phone_port}/api/state?key={key}"
        with urllib.request.urlopen(url, timeout=3) as r:
            return json.load(r)

    st = wait_for(state, 60)
    check(f"{label}: reopened with the old phone link", bool(st))
    if st:
        check(f"{label}: the old scoreboard came along", st["scoreboard"]["config"]["teams"]["home"]["name"] == "OLDHOME", st["scoreboard"]["config"]["teams"]["home"])
        rt = wait_for(lambda: (state()["feeds"][0]["status"].get("rtmp") or {}).get("ok"), 20)
        check(f"{label}: the old output runs", bool(rt), json.dumps(state()["feeds"])[:300])
    saved = support / "Quiver" / "settings.json"
    s = json.loads(saved.read_text()) if saved.exists() else {}
    check(f"{label}: settings in Quiver's folder", bool(s), saved)
    if imported:
        check(f"{label}: settings imported", s.get("importedFrom") == imported, s.get("importedFrom"))
    else:
        check(f"{label}: the old folder is left as it was", (old_data / "settings.json").exists(), sorted(x.name for x in support.iterdir()))
    procs = run(["pgrep", "-fl", "Quiver.app/Contents/MacOS"]).stdout
    check(f"{label}: running from the new name", str(renamed) in procs, procs.strip()[:300])
    run(["osascript", "-e", f'tell application id "{BUNDLE_ID}" to quit'])
    time.sleep(3)
    run(["pkill", "-f", f"{apps}/"])


def overlay_relay_config(folder, phone_port, rtmp_port, key):
    config = {
        "outputs": [{"id": "o1", "name": "Old Bug", "url": "http://127.0.0.1:18120/scorebug", "width": 1280, "height": 720, "fps": "29.97", "ndi": False, "rtmp": True, "rtmpKey": "oldbug"}],
        "settings": {"rtmpPort": rtmp_port, "updates": {"auto": False}},
        "scoreboard": {"teams": {"home": {"name": "OLDHOME", "color": "#123456"}}, "port": phone_port, "lan": False, "key": key},
    }
    (folder / "config.json").write_text(json.dumps(config))


def overlay_studio_settings(folder, phone_port, rtmp_port, key):
    settings = {
        "version": 3,
        "feeds": [{"id": "o1", "name": "Old Bug", "width": 1280, "height": 720, "fps": "29.97", "layers": [{"kind": "graphics"}], "ndi": False, "rtmp": True, "rtmpKey": "oldbug"}],
        "scoreboard": {"teams": {"home": {"name": "OLDHOME", "color": "#123456"}}},
        "phone": {"enabled": True, "port": phone_port, "key": key},
        "rtmpPort": rtmp_port,
        "updates": {"auto": False},
    }
    (folder / "settings.json").write_text(json.dumps(settings))
    (folder / "overlay-studio.log").write_text("the last run under the old name\n")


def upgrade_test():
    if not ZIP:
        print("SKIP  Upgrade (no zip given)")
        return
    upgrade_from("v1.2.0", "Overlay Relay.app", "Overlay Relay", overlay_relay_config, "Overlay Relay")
    upgrade_from("v2.1.0", "Overlay Studio.app", "Overlay Studio", overlay_studio_settings, None)


if __name__ == "__main__":
    for test in (outputs_test, display_test, reader_test, upgrade_test):
        try:
            test()
        except Exception as e:  # noqa: BLE001
            check(f"{test.__name__} ran", False, repr(e)[:400])
        run(["pkill", "-f", str(EXE)])
        time.sleep(1)
    print(f"\n{failures} failed" if failures else "\nAll checks passed")
    sys.exit(1 if failures else 0)
