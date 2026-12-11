"""Makes the pictures in docs/images from the app's real window.

The window runs in Chromium against the dev server (the real engine, no Mac
needed), with a few things a Linux machine doesn't have filled in: an NDI
runtime, a camera pointed at a scoreboard, the phone QR code and the output
preview. Run it from the repository after building the dev server:

    cargo build --release -p studio-engine --example ui_server
    python3 scripts/docs_pictures.py            # every picture
    python3 scripts/docs_pictures.py show game  # some of them

It starts the dev server itself (on port 18711) and needs Playwright with
Chromium (pip install playwright, then playwright install chromium), Pillow,
segno (for the QR code) and openpyxl (for a roster spreadsheet).
"""
import base64
import io
import json
import math
import os
import random
import re
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "docs" / "images"
PORT = 18711
APP = f"http://127.0.0.1:{PORT}"
LAN = "192.168.1.20"
PHONE_LINK = f"http://{LAN}:18120/?key=4e1f0c2a9b7d6e5f3a8c1b2d"
WINDOW = {"width": 1320, "height": 860}
FONT = "/usr/share/fonts/truetype/google-fonts/ofl/roboto/Roboto[wdth,wght].ttf"


def font(size, bold=True):
    try:
        f = ImageFont.truetype(FONT, size)
        try:
            f.set_variation_by_axes([700 if bold else 400, 100])
        except Exception:
            pass
        return f
    except OSError:
        return ImageFont.load_default(size)


def save(img, name, colors=None, dither=False):
    """Save a picture for the guide, as a small PNG (screenshots keep few colors well; graphics with
    gradients are dithered, so their few colors don't show as bands)."""
    OUT.mkdir(parents=True, exist_ok=True)
    img = img.convert("RGBA") if img.mode not in ("RGB", "RGBA") else img
    if colors:
        img = img.convert("RGB")
        few = img.quantize(colors=colors, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
        # Pillow only dithers against a palette it's given: this one's.
        img = img.quantize(palette=few, dither=Image.Dither.FLOYDSTEINBERG) if dither else few
    img.save(OUT / name, optimize=True)
    print(f"  {name}: {img.size[0]}x{img.size[1]}, {(OUT / name).stat().st_size // 1024} KB")


def shot_png(data):
    return Image.open(io.BytesIO(data))


# ---- a scoreboard to read, drawn ---------------------------------------------------------------

SEGMENTS = {"0": "abcdef", "1": "bc", "2": "abged", "3": "abgcd", "4": "fgbc", "5": "afgcd", "6": "afgedc", "7": "abc", "8": "abcdefg", "9": "abcdfg", " ": ""}


def seven_segment(d, x, y, w, h, ch, lit, dim):
    """One digit, seven bars, lit or faintly glowing."""
    t = max(3, w * 0.17)
    g = t * 0.18
    half = h / 2

    def bar(x0, y0, x1, y1, across):
        if across:
            return [(x0 + g, y0), (x0 + t / 2 + g, y0 - t / 2), (x1 - t / 2 - g, y0 - t / 2), (x1 - g, y0), (x1 - t / 2 - g, y0 + t / 2), (x0 + t / 2 + g, y0 + t / 2)]
        return [(x0, y0 + g), (x0 + t / 2, y0 + t / 2 + g), (x0 + t / 2, y1 - t / 2 - g), (x0, y1 - g), (x0 - t / 2, y1 - t / 2 - g), (x0 - t / 2, y0 + t / 2 + g)]

    l, r, top, mid, bot = x + t / 2, x + w - t / 2, y + t / 2, y + half, y + h - t / 2
    bars = {
        "a": bar(l, top, r, top, True), "g": bar(l, mid, r, mid, True), "d": bar(l, bot, r, bot, True),
        "f": bar(l, top, l, mid, False), "b": bar(r, top, r, mid, False), "e": bar(l, mid, l, bot, False), "c": bar(r, mid, r, bot, False),
    }
    on = SEGMENTS.get(ch, "")
    for k, pts in bars.items():
        d.polygon(pts, fill=lit if k in on else dim)


def digits(d, text, x, y, w, h, lit, dim, gap):
    """A number in seven-segment digits; returns its box."""
    cx = x
    for ch in text:
        if ch == ":":
            r = w * 0.09
            for fy in (0.32, 0.68):
                d.ellipse([cx + w * 0.12 - r, y + h * fy - r, cx + w * 0.12 + r, y + h * fy + r], fill=lit)
            cx += w * 0.34
            continue
        seven_segment(d, cx, y, w, h, ch, lit, dim)
        cx += w + gap
    return (x, y, cx - gap - x, h)


def scoreboard_picture():
    """A gym scoreboard, as a camera across the gym sees it (1280x720), and where its numbers are."""
    W, H = 1280, 720
    rnd = random.Random(7)
    img = Image.new("RGB", (W, H))
    d = ImageDraw.Draw(img)
    for yy in range(H):
        k = yy / H
        d.line([(0, yy), (W, yy)], fill=(int(118 - 40 * k), int(110 - 38 * k), int(98 - 34 * k)))
    # Cinder block lines on the wall.
    for yy in range(18, H, 46):
        d.line([(0, yy), (W, yy)], fill=(92, 86, 77), width=2)
        off = 0 if (yy // 46) % 2 else 70
        for xx in range(off, W, 140):
            d.line([(xx, yy), (xx, yy + 46)], fill=(92, 86, 77), width=2)
    bx, by, bw, bh = 150, 76, 980, 540
    d.rectangle([bx + 8, by + 10, bx + bw + 8, by + bh + 10], fill=(40, 36, 32))
    d.rectangle([bx, by, bx + bw, by + bh], fill=(18, 18, 20), outline=(60, 60, 64), width=6)
    d.rectangle([bx, by, bx + bw, by + 52], fill=(120, 24, 140))
    d.text((bx + bw / 2, by + 27), "PRAIRIE CREEK HORNETS", fill=(255, 255, 255), font=font(34), anchor="mm")
    white, red, amber = (235, 235, 235), (255, 52, 30), (255, 176, 32)
    dim_red, dim_amber = (52, 16, 12), (52, 38, 12)
    lab = font(30)
    d.text((bx + 160, by + 92), "HOME", fill=white, font=lab, anchor="mm")
    d.text((bx + bw - 160, by + 92), "GUEST", fill=white, font=lab, anchor="mm")
    d.text((bx + bw / 2, by + 92), "TIME", fill=white, font=lab, anchor="mm")
    boxes = {}
    boxes["homeScore"] = digits(d, "42", bx + 70, by + 140, 80, 150, red, dim_red, 22)
    boxes["awayScore"] = digits(d, "38", bx + bw - 252, by + 140, 80, 150, red, dim_red, 22)
    boxes["clock"] = digits(d, " 6:24", bx + 300, by + 140, 74, 132, amber, dim_amber, 18)
    d.text((bx + bw / 2, by + 340), "PERIOD", fill=white, font=lab, anchor="mm")
    boxes["period"] = digits(d, "3", bx + bw / 2 - 30, by + 392, 60, 104, red, dim_red, 16)
    d.text((bx + 160, by + 340), "FOULS", fill=white, font=lab, anchor="mm")
    d.text((bx + bw - 160, by + 340), "FOULS", fill=white, font=lab, anchor="mm")
    boxes["homeFouls"] = digits(d, "3", bx + 130, by + 392, 60, 104, amber, dim_amber, 16)
    boxes["awayFouls"] = digits(d, "5", bx + bw - 190, by + 392, 60, 104, amber, dim_amber, 16)
    d.text((bx + 160, by + 518), "BONUS ●", fill=(110, 110, 110), font=font(22), anchor="mm")
    d.text((bx + bw - 160, by + 518), "BONUS ●", fill=(255, 200, 60), font=font(22), anchor="mm")
    # A little camera noise and softness.
    img = img.filter(ImageFilter.GaussianBlur(0.8))
    px = img.load()
    for _ in range(26000):
        x, y = rnd.randrange(W), rnd.randrange(H)
        r, g, b = px[x, y]
        n = rnd.randint(-14, 14)
        px[x, y] = (max(0, min(255, r + n)), max(0, min(255, g + n)), max(0, min(255, b + n)))
    norm = {}
    for k, (x, y, w, h) in boxes.items():
        m = 10
        norm[k] = {"x": (x - m) / W, "y": (y - m) / H, "w": (w + 2 * m) / W, "h": (h + 2 * m) / H}
    return img, norm


# ---- the frame, explained ----------------------------------------------------------------------------


def frame_diagram():
    """The 1920x1080 frame with its coordinates, safe areas and where graphics usually go."""
    k = 0.5
    W, H = int(1920 * k), int(1080 * k)
    ox, oy = 76, 62
    img = Image.new("RGB", (W + ox + 16, H + oy + 16), (255, 255, 255))
    d = ImageDraw.Draw(img)
    # The checkerboard means see-through.
    for yy in range(0, H, 16):
        for xx in range(0, W, 16):
            c = (226, 228, 232) if (xx // 16 + yy // 16) % 2 else (240, 241, 244)
            d.rectangle([ox + xx, oy + yy, ox + min(W, xx + 16) - 1, oy + min(H, yy + 16) - 1], fill=c)
    # Title-safe area.
    sx, sy = 1920 * 0.05 * k, 1080 * 0.05 * k
    d.rectangle([ox + sx, oy + sy, ox + W - sx, oy + H - sy], outline=(70, 140, 230), width=2)
    d.text((ox + sx + 8, oy + sy + 6), "Title-safe area: keep text inside", fill=(40, 110, 210), font=font(15, False))
    # Where things usually go.
    def zone(x, y, w, h, label, fill, ink=(255, 255, 255)):
        d.rectangle([ox + x * k, oy + y * k, ox + (x + w) * k, oy + (y + h) * k], fill=fill)
        d.text((ox + (x + w / 2) * k, oy + (y + h / 2) * k), label, fill=ink, font=font(15), anchor="mm")
    zone(150, 714, 1000, 146, "Lower third (across 150, down 714 to 860)", (98, 60, 150))
    zone(296, 920, 1328, 96, "Scorebug (down 920 to 1016)", (30, 30, 34))
    zone(1520, 64, 290, 92, "Corner bug", (200, 60, 70))
    # Axes.
    blue = (30, 90, 200)
    f = font(17)
    d.line([(ox, oy - 28), (ox + W, oy - 28)], fill=blue, width=2)
    d.polygon([(ox + W, oy - 28), (ox + W - 10, oy - 33), (ox + W - 10, oy - 23)], fill=blue)
    d.text((ox + W / 2, oy - 44), "Across: 0 at the left edge to 1920 at the right", fill=blue, font=f, anchor="mm")
    d.line([(ox - 28, oy), (ox - 28, oy + H)], fill=blue, width=2)
    d.polygon([(ox - 28, oy + H), (ox - 33, oy + H - 10), (ox - 23, oy + H - 10)], fill=blue)
    txt = Image.new("RGBA", (H, 30), (255, 255, 255, 0))
    ImageDraw.Draw(txt).text((H / 2, 15), "Down: 0 at the top to 1080 at the bottom", fill=blue, font=f, anchor="mm")
    txt = txt.rotate(90, expand=True)
    img.paste(txt, (ox - 64, oy), txt)
    small = font(14, False)
    gray = (90, 90, 96)
    d.text((ox + 4, oy + 4), "0, 0", fill=gray, font=small)
    d.text((ox + W - 4, oy + H - 4), "1920, 1080", fill=gray, font=small, anchor="rd")
    d.ellipse([ox + W / 2 - 4, oy + H / 2 - 4, ox + W / 2 + 4, oy + H / 2 + 4], fill=gray)
    d.text((ox + W / 2 + 10, oy + H / 2), "960, 540 (the middle)", fill=gray, font=small, anchor="lm")
    d.rectangle([ox, oy, ox + W, oy + H], outline=(40, 40, 44), width=2)
    return img


# ---- the dev server and the show in the pictures ------------------------------------------------------


def invoke(cmd, args=None):
    req = urllib.request.Request(f"{APP}/invoke/{cmd}", data=json.dumps(args or {}).encode(), headers={"content-type": "application/json"}, method="POST")
    with urllib.request.urlopen(req) as r:
        return json.load(r)


def act(**a):
    return invoke("act", {"action": a})


def show(**a):
    return invoke("show", {"action": a})


def scoreboard(patch):
    return invoke("update_scoreboard", {"patch": patch})


def phone_ok():
    st = invoke("state")
    port = re.search(r":(\d+)/", st["phoneLink"]).group(1)
    key = re.search(r"key=([0-9a-f]+)", st["phoneLink"]).group(1)
    try:
        urllib.request.urlopen(f"http://127.0.0.1:{port}/api/state?key={key}").read()
        return True
    except OSError:
        return False


def start_server():
    exe = ROOT / "target" / "release" / "examples" / "ui_server"
    if not exe.exists():
        sys.exit("Build the dev server first: cargo build --release -p studio-engine --example ui_server")
    proc = subprocess.Popen([str(exe), str(PORT)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(100):
        try:
            invoke("state")
            if not phone_ok():
                proc.kill()
                sys.exit(f"Another copy of Quiver (or the dev server) has the phone port, {PORT + 1}: quit it first.")
            return proc
        except OSError:
            time.sleep(0.1)
    proc.kill()
    sys.exit("The dev server didn't start.")


def graphic(take, template, fields=None, name=""):
    layer = TEMPLATES[template]["layer"]
    return {"id": f"g{take}", "take": take, "name": name, "template": template, "layer": layer, "fields": fields or {}}


def set_up_show():
    """Two teams mid-game, a rundown and buttons, the scorebug and a lower third on air."""
    st = invoke("state")
    for g in st["show"]["rundown"] + st["show"]["buttons"]:
        show(type="remove", item=g["id"])
    scoreboard({"sport": "basketball", "teams": {"home": {"name": "Hornets", "color": "#8e3fb5"}, "away": {"name": "Mountaineers", "color": "#2f6fc4"}},
                "caption": "Senior night", "show": {"caption": False, "fouls": True, "shotClock": True}, "layout": {"position": "bottom", "scale": 100}})
    act(type="set-score", team="home", value=42)
    act(type="set-score", team="away", value=38)
    act(type="period", delta=2)
    act(type="clock", op="set", value="6:24")
    act(type="shot-clock", value="14")
    for _ in range(3):
        act(type="fouls", team="home", delta=1)
    for _ in range(5):
        act(type="fouls", team="away", delta=1)
    rundown = [
        graphic(101, "fullscreen-starting", {"minutes": "5"}, "Starting soon"),
        graphic(102, "fullscreen-matchup", {"subtitle": "Varsity · 7:00 PM"}),
        graphic(103, "fullscreen-lineup", {}, "Hornets starters"),
        graphic(201, "lower-third-name", {"name": "Dana Price", "title": "Head Coach"}),
        graphic(202, "lower-third-player", {"name": "Jordan Smith", "number": "23", "details": "Senior · Guard", "stat": "18 PTS · 7 REB"}),
        graphic(203, "lower-third-duo", {}, "Broadcast crew"),
        graphic(104, "fullscreen-score", {"label": "Halftime"}, "Halftime"),
        graphic(105, "fullscreen-points", {}, "Keys to the game"),
    ]
    buttons = [
        graphic(301, "bug-sponsor", {}, "Sponsors"),
        graphic(302, "bug-text", {"text": "Live"}, "LIVE"),
        graphic(303, "ticker-crawl", {}, "Scores ticker"),
        graphic(304, "bug-social", {}, "Social"),
    ]
    for g in rundown:
        show(type="save", item=g, list="rundown")
    for g in buttons:
        show(type="save", item=g, list="buttons")
    feed = {"id": "f1graphics", "name": "Graphics", "width": 1920, "height": 1080, "fps": "29.97",
            "layers": [{"id": "l1", "kind": "graphics", "name": "", "url": "", "visible": True, "only": []}],
            "ndi": True, "ndiGroups": "", "srt": True, "srtPort": 9000, "srtLatency": 120, "srtPassphrase": "", "rtmp": False, "rtmpKey": "",
            "display": False, "displayScreen": "", "keyScreen": "", "background": "#000000", "ndiBackground": False, "bitrate": 0}
    for f in st["settings"]["feeds"]:
        invoke("remove_feed", {"id": f["id"]})
    try:
        invoke("save_feed", {"feed": feed})
    except Exception as e:  # the dev server may not run NDI; the pictures show it working
        print("  (the output didn't save here:", e, ")")
    act(type="on-air", on=True)
    show(type="take", item="302")
    show(type="take", item="201")
    show(type="cue", item="202")


# What a Mac has that the dev server doesn't: the NDI runtime, a camera, the
# phone link's QR code, and outputs that are running. The window asks the
# app for these (invoke) like it always does; this answers for the Mac.
MOCK = r"""
(() => {
  let real = null;
  window.__DOCS__ = { state: null, sources: null };
  Object.defineProperty(window, '__TAURI__', {
    configurable: true,
    get() { return real; },
    set(v) {
      const inv = v.core.invoke;
      v.core.invoke = async (cmd, args) => {
        const r = await inv(cmd, args);
        const f = window.__DOCS__[cmd];
        return f ? f(r) : r;
      };
      real = v;
    },
  });
})();
"""


# What a Windows PC shows instead (the window reads the platform from its user agent).
WINDOWS_UA = ("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) "
              "Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0")
WINDOWS_SOURCES = {
    "screens": [{"id": "ac10-4098-0", "name": "DELL P2314H", "width": 1920, "height": 1080, "main": False},
                {"id": "1e6d-7750-1", "name": "LG HDR 4K", "width": 3840, "height": 2160, "main": True}],
    "cameras": [{"id": "cam1", "name": "MiraBox Capture"}, {"id": "cam2", "name": "Blackmagic Design"}],
    "ndiSources": ["STUDIO-PC (vMix - Output 1)"],
    "ndi": {"ok": True, "version": "6.4.0.2", "path": r"C:\Program Files\NDI\NDI 6 Tools\Runtime\Processing.NDI.Lib.x64.dll"},
    "dataDir": r"C:\Users\you\AppData\Roaming\Quiver",
}


def mock_js(reader=None, windows=False):
    import segno
    qr = segno.make(PHONE_LINK, error="m").svg_inline(scale=4, border=0, dark="#000", light="#fff")
    sources = WINDOWS_SOURCES if windows else {
        "screens": [{"id": "s2", "name": "ATEM Mini Pro", "width": 1920, "height": 1080, "main": False},
                    {"id": "s1", "name": "Built-in Retina Display", "width": 1512, "height": 982, "main": True}],
        "cameras": [{"id": "cam1", "name": "USB Capture HDMI"}, {"id": "cam2", "name": "FaceTime HD Camera"}],
        "ndiSources": ["STUDIO-PC (vMix - Output 1)"],
        "ndi": {"ok": True, "version": "6.1.1", "path": "/Library/NDI SDK for Apple/lib/macOS/libndi_advanced.dylib"},
        "lanAddress": LAN, "phoneQr": qr, "dataDir": "/Users/you/Library/Application Support/Quiver",
    }
    sources = dict(sources, lanAddress=LAN, phoneQr=qr)
    return f"""
window.__DOCS__.sources = () => ({json.dumps(sources)});
window.__DOCS__.state = (s) => {{
  s.phoneLink = {json.dumps(PHONE_LINK)};
  for (const f of s.feeds || []) {{
    f.status = Object.assign({{}}, f.status, {{ running: true, fps: 29.97,
      ndi: {{ ok: true, watching: 1, detail: 'Sending' }},
      srt: {{ ok: true, watching: 0, detail: 'Waiting for receivers' }},
      layers: (f.status.layers || []).map((l) => Object.assign({{}}, l, {{ status: '' }})) }});
  }}
  const reader = {json.dumps(reader)};
  if (reader) {{
    s.settings.reader = Object.assign({{}}, s.settings.reader, reader.settings);
    s.reader = reader.status;
    for (const f of s.scoreboard.fields) {{
      const r = reader.reads[f.field];
      if (r) Object.assign(f, {{ raw: r[0], value: r[1], source: 'reader' }});
    }}
  }}
  return s;
}};
0;
"""


def open_app(browser, previews=None, reader=None, viewport=WINDOW, scale=1, windows=False):
    page = browser.new_page(viewport=viewport, device_scale_factor=scale, user_agent=WINDOWS_UA if windows else None)
    page.add_init_script(MOCK)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.errors = errors

    def preview(route):
        name = route.request.url.split("/preview/")[1].split("?")[0]
        body = (previews or {}).get(name) or (previews or {}).get("*")
        if body:
            route.fulfill(status=200, content_type="image/png", body=body)
        else:
            route.fulfill(status=404, body="")
    page.route("**/preview/**", preview)
    page.goto(APP + "/")
    page.wait_for_timeout(600)
    page.evaluate(mock_js(reader, windows))
    page.wait_for_timeout(900)
    return page


def program_png(browser, wait=2200):
    """What the outputs send right now, see-through where nothing is."""
    st = invoke("state")
    g = st["graphics"]
    page = browser.new_page(viewport={"width": 1920, "height": 1080})
    page.goto(f"{g['base']}/gfx/program.html?t={g['token']}")
    page.wait_for_timeout(wait)
    png = page.screenshot(omit_background=True)
    page.close()
    return png


def tab(page, name):
    page.click(f".tab[data-tab={name}]")
    page.wait_for_timeout(700)


TEMPLATES = {}


# ---- the pictures ----------------------------------------------------------------------------------------


def union_clip(page, selectors, pad=8):
    boxes = [page.locator(s).first.bounding_box() for s in selectors]
    boxes = [b for b in boxes if b]
    x0 = min(b["x"] for b in boxes) - pad
    y0 = min(b["y"] for b in boxes) - pad
    x1 = max(b["x"] + b["width"] for b in boxes) + pad
    y1 = max(b["y"] + b["height"] for b in boxes) + pad
    return {"x": max(0, x0), "y": max(0, y0), "width": x1 - max(0, x0), "height": y1 - max(0, y0)}


def pictures_show(browser):
    page = open_app(browser)
    tab(page, "show")
    page.wait_for_timeout(1500)
    save(shot_png(page.screenshot()), "show-tab.png", colors=256)
    # The keyboard list, with a Take ID being typed.
    page.mouse.click(5, 300)
    page.keyboard.press("?")
    page.keyboard.type("20")
    page.wait_for_timeout(400)
    save(shot_png(page.screenshot(clip=union_clip(page, [".show-bar", ".keys-panel"]))), "show-keys.png", colors=256)
    page.keyboard.press("Escape")
    page.keyboard.press("Escape")
    # Picking a template, then filling it in.
    page.locator(".show-lists .card").first.locator("button:text-is('+ Add')").click()
    page.wait_for_timeout(2500)
    save(shot_png(page.locator(".modal-box").screenshot()), "show-picker.png", colors=256)
    page.locator(".tpl-card:has(.tpl-name:text-is('Name and title'))").first.click()
    page.wait_for_timeout(700)
    boxes = page.locator(".editor .tfield input[type=text]")
    boxes.nth(0).fill("Sam Ortiz")
    boxes.nth(1).fill("Athletic Director")
    page.wait_for_timeout(900)
    save(shot_png(page.locator(".modal-box").screenshot()), "show-editor.png", colors=256)
    page.keyboard.press("Escape")
    report(page)


def pictures_channels(browser):
    """Two channels: the broadcast on CG 1, the gym's videoboard on CG 2."""
    st = invoke("state")
    board = dict(st["settings"]["feeds"][0], id="f2board", name="Videoboard", srt=False, srtPort=9001,
                 layers=[{"id": "l2", "kind": "graphics", "name": "", "url": "", "visible": True, "only": [], "channel": 2}])
    invoke("save_feed", {"feed": board})
    starters = next(g for g in st["show"]["rundown"] if g["take"] == 103)
    show(type="save", item=dict(starters, channel=2), list="rundown")
    show(type="save", item=dict(graphic(305, "fullscreen-sponsors", {}, "Board sponsors"), channel=2), list="buttons")
    show(type="take", item="305")
    try:
        page = open_app(browser)
        tab(page, "show")
        page.wait_for_timeout(1500)
        save(shot_png(page.screenshot()), "show-channels.png", colors=256)
        report(page)
    finally:
        # Back to the one channel the other pictures show.
        show(type="clear-all", channel=2)
        show(type="remove", item="305")
        show(type="save", item=dict(starters, channel=1), list="rundown")
        invoke("remove_feed", {"id": "f2board"})


def use_scorebug(template):
    bug = invoke("state")["show"]["scorebug"]
    if bug["template"] != template:
        bug["template"] = template
        show(type="save", item=bug, list="")


def set_football():
    scoreboard({"sport": "football", "show": {"shotClock": True}})
    use_scorebug("football-bold")
    act(type="set-score", team="home", value=21)
    act(type="set-score", team="away", value=17)
    act(type="clock", op="set", value="2:07")
    st = invoke("state")["scoreboard"]["display"]
    now = int(re.sub(r"\D", "", st["period"]) or 1)
    if now != 4:
        act(type="period", delta=4 - now)
    act(type="reset-timeouts")
    act(type="timeouts", team="home", delta=-1)
    act(type="timeouts", team="away", delta=-2)
    act(type="possession", team="home")
    act(type="flag", on=False)
    act(type="down", value=3)
    act(type="to-go", value="4")
    act(type="ball-on", value="35")
    act(type="shot-clock", value="25")


def set_baseball(sport="baseball"):
    scoreboard({"sport": sport})
    use_scorebug("baseball-bold")
    act(type="set-score", team="home", value=3)
    act(type="set-score", team="away", value=2)
    st = invoke("state")["scoreboard"]["display"]
    now = int(re.sub(r"\D", "", st["inning"]) or 1)
    if now != 7:
        act(type="inning", delta=7 - now)
    if invoke("state")["scoreboard"]["display"]["top"]:
        act(type="half-inning", delta=1)
    outs = int(invoke("state")["scoreboard"]["display"]["outs"] or 0)
    if outs != 1:
        act(type="outs", delta=1 - outs)
    act(type="count", balls=2, strikes=1)
    act(type="clear-bases")
    act(type="base", base=1)
    act(type="base", base=3)


def set_basketball():
    scoreboard({"sport": "basketball"})
    use_scorebug("basketball-bold")
    act(type="set-score", team="home", value=42)
    act(type="set-score", team="away", value=38)
    st = invoke("state")["scoreboard"]["display"]
    now = int(re.sub(r"\D", "", st["period"]) or 1)
    if now != 3:
        act(type="period", delta=3 - now)
    act(type="clock", op="set", value="6:24")
    act(type="shot-clock", value="14")
    act(type="reset-fouls")
    for _ in range(3):
        act(type="fouls", team="home", delta=1)
    for _ in range(5):
        act(type="fouls", team="away", delta=1)


def scorebug_only(fn):
    """Just the scorebug on air, for a picture of it."""
    st = invoke("state")
    # What's on air, by channel and then layer.
    live = [(int(c), layer, v["id"]) for c, layers in st["show"]["live"].items() for layer, v in layers.items()]
    for c, layer, _ in live:
        if layer != "scorebug":
            show(type="clear", layer=layer, channel=c)
    try:
        return fn()
    finally:
        for _, layer, item in live:
            if layer != "scorebug":
                show(type="take", item=item)


def pictures_game(browser):
    # The three scorebugs.
    strips = []
    back = backdrop().convert("RGBA")
    for setup, caption in ((set_basketball, "Senior night"), (set_football, "Homecoming"), (set_baseball, "Live from Hornet Field")):
        setup()
        scoreboard({"caption": caption, "show": {"caption": True}})
        png = scorebug_only(lambda: program_png(browser, 2600))
        scoreboard({"caption": "Senior night", "show": {"caption": False}})
        fg = Image.open(io.BytesIO(png)).convert("RGBA")
        x0, y0, x1, y1 = fg.getchannel("A").point(lambda a: 255 if a > 8 else 0).getbbox()
        bg = back.copy()
        bg.alpha_composite(fg)
        strips.append((bg, (x0, y0, x1, y1)))
    x0 = min(b[0] for _, b in strips) - 24
    x1 = max(b[2] for _, b in strips) + 24
    crops = [bg.crop((x0, b[1] - 20, x1, b[3] + 20)).convert("RGB") for bg, b in strips]
    sheet = Image.new("RGB", (x1 - x0, sum(c.size[1] for c in crops) + 8 * (len(crops) - 1)), (255, 255, 255))
    y = 0
    for c in crops:
        sheet.paste(c, (0, y))
        y += c.size[1] + 8
    k = 1125 / sheet.size[0]
    save(sheet.resize((1125, int(sheet.size[1] * k)), Image.LANCZOS), "scorebugs.png", colors=256)

    # The Game tab for each sport.
    set_football()
    page = open_app(browser, previews={"*": program_png(browser)})
    tab(page, "game")
    page.wait_for_timeout(1200)
    save(shot_png(page.locator(".game > div:first-child > .card").first.screenshot()), "game-football.png", colors=256)
    page.close()
    set_baseball()
    page = open_app(browser, previews={"*": program_png(browser)})
    tab(page, "game")
    page.wait_for_timeout(1200)
    save(shot_png(page.locator(".game > div:first-child > .card").first.screenshot()), "game-baseball.png", colors=256)
    page.close()
    set_basketball()
    page = open_app(browser, previews={"*": program_png(browser)})
    tab(page, "game")
    page.wait_for_timeout(1500)
    save(shot_png(page.screenshot()), "game-basketball.png", colors=256)
    report(page)


def pictures_rosters(browser):
    """A team's card with its roster spreadsheet linked, and a Player lower third picked from it."""
    import tempfile
    import openpyxl
    book = Path(tempfile.mkdtemp()) / "Hornets basketball.xlsx"
    wb = openpyxl.Workbook()
    head = ["#", "Name", "Position", "Grade", "Height", "Stat", "Starter"]
    sheets = {
        "Varsity": [
            (3, "Jordan Smith", "Guard", "Senior", "6'0\"", "14.5 PPG · 4.0 APG", "x"),
            (11, "Ty Moore", "Guard", "Junior", "5'11\"", "9.0 PPG · 3.5 SPG", "x"),
            (23, "Cam Ellis", "Forward", "Senior", "6'4\"", "12.0 PPG · 8.5 RPG", "x"),
            (31, "Drew Patel", "Forward", "Sophomore", "6'2\"", "7.5 PPG · 6.0 RPG", "x"),
            (44, "Marcus Lee", "Center", "Junior", "6'7\"", "10.0 PPG · 2.5 BPG", "x"),
            (5, "Eli Brooks", "Guard", "Freshman", "5'9\"", "", ""),
            (12, "Sam Ortiz", "Forward", "Junior", "6'1\"", "", ""),
            (20, "Nate Rivera", "Guard", "Sophomore", "5'10\"", "", ""),
        ],
        "JV": [(2, "Luke Hart", "Guard", "Sophomore", "5'8\"", "", "x")],
    }
    for i, (name, rows) in enumerate(sheets.items()):
        ws = wb.active if i == 0 else wb.create_sheet()
        ws.title = name
        ws.append(head)
        for r in rows:
            ws.append(list(r))
    wb.save(book)
    invoke("pick_roster", {"team": "home", "path": str(book)})
    page = open_app(browser, previews={"*": program_png(browser)})
    tab(page, "game")
    page.wait_for_timeout(1500)
    save(shot_png(page.locator(".team").first.screenshot()), "rosters-game.png", colors=256)
    tab(page, "show")
    page.locator(".show-lists .card").first.locator("button:text-is('+ Add')").click()
    page.wait_for_timeout(2500)
    page.locator(".tpl-card:has(.tpl-name:text-is('Player'))").first.click()
    page.wait_for_timeout(700)
    page.locator(".editor .field select").first.select_option(label="23 · Cam Ellis")
    page.wait_for_timeout(1200)
    save(shot_png(page.locator(".modal-box").screenshot()), "rosters-editor.png", colors=256)
    page.keyboard.press("Escape")
    invoke("clear_roster", {"team": "home"})
    report(page)


def pictures_phone(browser):
    st = invoke("state")
    port = re.search(r":(\d+)/", st["phoneLink"]).group(1)
    key = re.search(r"key=([0-9a-f]+)", st["phoneLink"]).group(1)
    phones = []
    for setup in (lambda: set_baseball("softball"), set_football, set_basketball):
        setup()
        program = program_png(browser)
        ph = browser.new_page(viewport={"width": 390, "height": 844}, device_scale_factor=2, is_mobile=True, has_touch=True)
        ph.route("**/preview/**", (lambda body: lambda r: r.fulfill(status=200, content_type="image/png", body=body))(program))
        ph.goto(f"http://127.0.0.1:{port}/?key={key}")
        ph.wait_for_timeout(1500)
        phones.append(Image.open(io.BytesIO(ph.screenshot(full_page=True))).convert("RGB"))
        ph.close()
    h = max(p.size[1] for p in phones)
    sheet = Image.new("RGB", (sum(p.size[0] for p in phones) + 60, h), (255, 255, 255))
    x = 0
    for p in phones:
        sheet.paste(p, (x, 0))
        x += p.size[0] + 30
    sheet.thumbnail((1400, 1600), Image.LANCZOS)
    save(sheet, "phone.png", colors=256)


def pictures_outputs(browser):
    page = open_app(browser, viewport={"width": 1320, "height": 1240})
    tab(page, "game")
    tab(page, "outputs")
    page.wait_for_timeout(1200)
    save(shot_png(page.locator("#tab-outputs .card").first.screenshot()), "outputs.png", colors=256)
    report(page)


def pictures_reader(browser):
    board, boxes = scoreboard_picture()
    buf = io.BytesIO()
    board.save(buf, "PNG")
    reads = {"homeScore": ["42", "42"], "awayScore": ["38", "38"], "clock": ["6:24", "6:24"], "period": ["3", "3rd"], "homeFouls": ["3", "3"], "awayFouls": ["5", "5"]}
    reader = {
        "settings": {"enabled": True, "kind": "camera", "device": "cam1", "rate": 10,
                     "boxes": [dict(field=k, style="segments", digits=0, slant=0, **b) for k, b in boxes.items()]},
        "status": {"running": True, "width": 1280, "height": 720, "rate": 9.9},
        "reads": reads,
    }
    page = open_app(browser, previews={"reader": buf.getvalue()}, reader=reader, viewport={"width": 1320, "height": 900})
    tab(page, "game")
    tab(page, "reader")
    page.wait_for_timeout(1500)
    save(shot_png(page.screenshot()), "reader.png", colors=256)
    report(page)


def pictures_frame(browser):
    save(frame_diagram(), "frame.png", colors=64)


def pictures_windows(browser):
    """The Settings tab as the Windows version shows it."""
    page = open_app(browser, viewport={"width": 1320, "height": 1140}, windows=True)
    # The dev server calls itself 3.0.0; the Windows version starts at 2.0.0 (and is up to date).
    page.evaluate("const prev = window.__DOCS__.state; window.__DOCS__.state = (s) => Object.assign(prev(s), { version: '2.0.0', update: { status: 'up-to-date' } }); 0")
    tab(page, "outputs")  # loads the PC's displays, cameras and NDI
    tab(page, "settings")
    page.wait_for_timeout(900)
    save(shot_png(page.screenshot()), "windows-settings.png", colors=256)
    report(page)


# Signed in, as the account card shows it (the dev server isn't signed in to anything).
ACCOUNT = {
    "signedIn": True, "name": "Dana Price", "email": "dana@example.com", "device": "Dana's MacBook Air", "website": "artemis-av.com",
    "signingIn": None, "notice": None, "sync": {"on": True, "graphics": True, "teams": True},
    "status": {"state": "ok", "message": "", "last": 0, "used": 13_002_342, "limit": 262_144_000},
}


def account_as(page, account):
    page.evaluate("""(a) => { const prev = window.__DOCS__.state; window.__DOCS__.state = (s) => {
        const st = prev(s); st.account = JSON.parse(JSON.stringify(a));
        if (st.account.status) st.account.status.last = Date.now() - 2 * 60 * 1000;
        return st; }; }""", account)


def pictures_account(browser):
    """The account card on the Settings tab: signing in, and signed in with sync on."""
    page = open_app(browser, viewport={"width": 1320, "height": 900})
    signing_in = dict(ACCOUNT, signedIn=False, name="", email="", signingIn={"code": "BCDF-GHJK", "link": "https://artemis-av.com/link?code=BCDF-GHJK"})
    account_as(page, signing_in)
    tab(page, "settings")
    page.wait_for_timeout(900)
    save(shot_png(page.screenshot(clip=union_clip(page, ["#accountCard"], pad=12))), "account-sign-in.png", colors=128)
    account_as(page, ACCOUNT)
    page.wait_for_timeout(900)
    save(shot_png(page.screenshot(clip=union_clip(page, ["#accountCard"], pad=12))), "account-sync.png", colors=128)
    report(page)


WEB_KEY = "9c41e07d2b5a8f3e6d1c0b7a"
WEB_LINK = f"http://{LAN}:18120/app/?key={WEB_KEY}"


def pictures_web(browser):
    """Web control: its card on the Settings tab, and signing in on another computer."""
    import segno
    qr = segno.make(WEB_LINK, error="m").svg_inline(scale=4, border=0, dark="#000", light="#fff")
    page = open_app(browser, viewport={"width": 1320, "height": 1100})
    page.evaluate("""([link, key, qr]) => {
        const prev = window.__DOCS__.state;
        window.__DOCS__.state = (s) => {
          const st = prev(s);
          st.webLink = link;
          st.webClients = [{ address: '192.168.1.31', seen: 0 }, { address: '192.168.1.44', seen: 1 }];
          st.settings.web = { enabled: true, key };
          return st;
        };
        const src = window.__DOCS__.sources;
        window.__DOCS__.sources = (r) => Object.assign(src(r), { webQr: qr });
    }""", [WEB_LINK, WEB_KEY, qr])
    page.wait_for_timeout(900)
    tab(page, "settings")
    page.wait_for_timeout(1200)
    save(shot_png(page.screenshot(clip=union_clip(page, ["#webCard"], pad=12))), "web-control.png", colors=128)
    report(page)
    # Signing in on another computer, with the access code half typed.
    port = PORT + 1
    page = browser.new_page(viewport={"width": 560, "height": 380})
    page.goto(f"http://127.0.0.1:{port}/app/")
    page.wait_for_timeout(500)
    page.fill("#code", "9c41 e07d 2b5a 8f")
    save(shot_png(page.screenshot()), "web-sign-in.png", colors=64)
    page.close()


def report(page):
    if page.errors:
        print("  page errors:", page.errors)
    page.close()


# ---- the designer, and the course in docs/06-designing-graphics.md ----------------------------------------


def insp_row(page, label):
    return page.locator(f".d-insp .d-row:has(> label:text-is('{label}'))").first


def set_pos(page, x, y, w, h):
    r = insp_row(page, "Across, down").locator("input")
    r.nth(0).fill(str(x))
    r.nth(1).fill(str(y))
    r = insp_row(page, "Width, height").locator("input")
    r.nth(0).fill(str(w))
    r.nth(1).fill(str(h))


def add(page, kind):
    page.select_option(".d-add", kind)
    page.wait_for_timeout(300)


def anim(page, which, preset, ms=None, after=None):
    row = insp_row(page, which)
    row.locator("select").select_option(preset)
    page.wait_for_timeout(150)
    row = insp_row(page, which)
    nums = row.locator("input[type=number]")
    if ms is not None:
        nums.nth(0).fill(str(ms))
    if after is not None:
        nums.nth(1).fill(str(after))


def pick_object(page, name):
    page.locator(f".d-tree .d-obj:has(.d-name:text-is('{name}'))").first.click()
    page.wait_for_timeout(250)


def name_it(page, name):
    page.locator(".d-insp input.d-objname").fill(name)
    page.wait_for_timeout(150)


def color(page, section, value):
    """A color in a section of the inspector: a hex color, or a link like game.home.color."""
    sec = page.locator(f".d-insp .d-sec:has(h3:text-is('{section}'))").first
    if value.startswith("#"):
        sec.locator(".d-color select").first.select_option("")
        page.wait_for_timeout(150)
        sec = page.locator(f".d-insp .d-sec:has(h3:text-is('{section}'))").first
        sec.locator(".d-color input[type=color]").first.fill(value)
    else:
        sec.locator(".d-color select").first.select_option(value)
    page.wait_for_timeout(200)


def text_color(page, value):
    row = page.locator(".d-insp .d-sec:has(h3:text-is('Text')) .d-row:has(> label:text-is('Color'))").first
    if value.startswith("#"):
        row.locator("input[type=color]").first.fill(value)
    else:
        row.locator(".d-color select").first.select_option(value)
    page.wait_for_timeout(200)


def nothing_selected(page):
    """Click an empty spot of the canvas: the scene's own settings show."""
    page.keyboard.press("Escape")
    page.locator(".d-tools .d-title").click()
    page.keyboard.press("Escape")
    page.wait_for_timeout(300)


def ask_answer(page, text):
    page.locator(".modal.ask input").fill(text)
    page.locator(".modal.ask .btn.primary").click()
    page.wait_for_timeout(300)


def clip_of(page, selector, pad=0):
    return union_clip(page, [selector], pad)


def zoom_to(page, zoom, x, y):
    """Zoom the canvas and scroll so stage point (x, y) is in the middle of the view."""
    page.select_option(".d-tools select[title^='Zoom']", zoom)
    page.wait_for_timeout(400)
    page.evaluate(f"""(() => {{ const v = document.querySelector('.d-viewport'); const c = document.querySelector('.d-canvas');
      const k = {float(zoom)}; v.scrollLeft = c.offsetLeft + {x} * k - v.clientWidth / 2; v.scrollTop = c.offsetTop + {y} * k - v.clientHeight / 2; }})()""")
    page.wait_for_timeout(300)


def pictures_design(browser):
    view = {"width": 1440, "height": 900}
    page = open_app(browser, viewport=view)
    tab(page, "design")
    page.wait_for_timeout(1000)

    # A tour: a built-in scene open, an object selected.
    # Exactly "Name and title": the looks have their own ("Glass name and title").
    page.locator(".d-scene", has=page.locator(".grow", has_text=re.compile(r"^Name and title$"))).first.click()
    page.wait_for_timeout(600)
    pick_object(page, "name")
    page.wait_for_timeout(400)
    save(shot_png(page.screenshot()), "design-tour.png", colors=256)

    # 1. A new scene.
    page.click("button[title='A new, empty scene']")
    page.wait_for_timeout(500)
    insp_row(page, "Name").locator("input").fill("Coach")
    page.wait_for_timeout(300)
    save(shot_png(page.screenshot()), "course-1-new.png", colors=256)

    # 2. The bar and the stripe.
    add(page, "rect")
    name_it(page, "bar")
    set_pos(page, 150, 760, 800, 100)
    color(page, "Look", "game.home.color")
    add(page, "rect")
    name_it(page, "stripe")
    set_pos(page, 150, 760, 12, 100)
    color(page, "Look", "#ffc629")
    zoom_to(page, "0.75", 560, 800)
    save(shot_png(page.screenshot()), "course-2-bar.png", colors=256)

    # 3. The name and the title.
    add(page, "text")
    name_it(page, "name")
    set_pos(page, 182, 768, 740, 56)
    page.locator(".d-insp textarea.d-text").fill("Dana Price")
    insp_row(page, "Size").locator("input").first.fill("44")
    text_color(page, "game.home.color|ink")
    insp_row(page, "Align").locator("select").first.select_option("left")
    insp_row(page, "Letters").locator("select").first.select_option("upper")
    add(page, "text")
    name_it(page, "title")
    set_pos(page, 182, 820, 740, 32)
    page.locator(".d-insp textarea.d-text").fill("Head Coach")
    insp_row(page, "Size").locator("input").first.fill("26")
    insp_row(page, "Font").locator("select").first.select_option("400")
    text_color(page, "game.home.color|ink")
    insp_row(page, "Align").locator("select").first.select_option("left")
    page.wait_for_timeout(400)
    zoom_to(page, "0.75", 560, 800)
    save(shot_png(page.screenshot()), "course-3-text.png", colors=256)

    # 4. Publish the name and the title.
    pick_object(page, "name")
    page.locator(".d-insp button", has_text="Publish as a field…").first.click()
    page.wait_for_timeout(300)
    ask_answer(page, "Name")
    pick_object(page, "title")
    page.locator(".d-insp button", has_text="Publish as a field…").first.click()
    page.wait_for_timeout(300)
    ask_answer(page, "Title")
    nothing_selected(page)
    page.locator(".d-insp").evaluate("e => e.scrollTop = e.scrollHeight")
    page.wait_for_timeout(200)
    save(shot_png(page.screenshot()), "course-4-fields.png", colors=256)

    # 5. Animation.
    pick_object(page, "bar")
    anim(page, "On", "wipe-right", 500)
    pick_object(page, "stripe")
    anim(page, "On", "wipe-down", 300, 100)
    pick_object(page, "name")
    anim(page, "On", "slide-right", 400, 200)
    pick_object(page, "title")
    anim(page, "On", "fade", 300, 400)
    nothing_selected(page)
    anim(page, "Off", "fade", 300)
    page.wait_for_timeout(300)
    page.locator("button[title='Play the scene going on air']").click()
    page.wait_for_timeout(450)
    save(shot_png(page.screenshot(clip=clip_of(page, ".d-director"))), "course-5-director.png", colors=256)
    page.wait_for_timeout(1500)
    pick_object(page, "name")
    page.locator(".d-insp").evaluate("e => e.scrollTop = e.scrollHeight")
    page.wait_for_timeout(200)
    save(shot_png(page.screenshot()), "course-5-animation.png", colors=256)

    # 6. Save, and use it on the Show tab.
    page.keyboard.press("Escape")
    page.locator(".d-tools .btn.primary", has_text="Save").click()
    page.wait_for_timeout(800)
    tab(page, "show")
    page.locator(".show-lists .card").first.locator("button:text-is('+ Add')").click()
    page.wait_for_timeout(2000)
    page.locator(".tpl-card:has(.tpl-name:text-is('Coach'))").first.click()
    page.wait_for_timeout(700)
    boxes = page.locator(".editor .tfield input[type=text]")
    boxes.nth(0).fill("Chris Lane")
    boxes.nth(1).fill("Assistant Coach")
    page.wait_for_timeout(900)
    save(shot_png(page.locator(".modal-box").screenshot()), "course-6-show.png", colors=256)
    page.keyboard.press("Escape")

    # Game data: a score banner.
    tab(page, "design")
    page.click("button[title='A new, empty scene']")
    page.wait_for_timeout(400)
    insp_row(page, "Name").locator("input").fill("Score banner")
    insp_row(page, "Kind").locator("select").select_option("other")
    insp_row(page, "Goes on").locator("select").select_option("bug2")
    add(page, "rect")
    name_it(page, "banner")
    set_pos(page, 560, 60, 800, 72)
    color(page, "Look", "#ffffff")
    add(page, "text")
    name_it(page, "score")
    set_pos(page, 560, 60, 800, 72)
    text_color(page, "#111111")
    box = page.locator(".d-insp textarea.d-text")
    box.fill("")
    for v, after in (("{game.home.name}", " "), ("{game.home.score}", "  ·  "), ("{game.away.name}", " "), ("{game.away.score}", "")):
        page.locator(".d-insp select.d-insert").select_option(v)
        if after:
            box.press("End")
            box.type(after)
    insp_row(page, "Size").locator("input").first.fill("36")
    insp_row(page, "Letters").locator("select").first.select_option("upper")
    page.wait_for_timeout(500)
    zoom_to(page, "0.75", 960, 260)
    save(shot_png(page.screenshot()), "course-7-data.png", colors=256)
    page.locator(".d-tools .btn.primary", has_text="Save").click()
    page.wait_for_timeout(600)
    report(page)


# ---- every built-in template, on a stand-in picture ------------------------------------------------------


def backdrop(size=(1920, 1080)):
    """A dim, blurred stand-in for the camera picture behind the graphics."""
    img = Image.new("RGB", size)
    d = ImageDraw.Draw(img)
    for yy in range(size[1]):
        k = yy / size[1]
        d.line([(0, yy), (size[0], yy)], fill=(int(70 + 40 * k), int(84 + 30 * k), int(100 + 10 * k)))
    d.rectangle([0, int(size[1] * 0.62), size[0], size[1]], fill=(150, 118, 82))
    for xx in range(0, size[0], 240):
        d.line([(xx, int(size[1] * 0.62)), (xx - 300, size[1])], fill=(165, 132, 94), width=6)
    return img.filter(ImageFilter.GaussianBlur(10))


# The part of the frame each kind of template uses (all of it for full screens).
CROPS = {"scorebug": (180, 820, 1740, 1056), "lower-third": (60, 640, 1880, 904), "ticker": (0, 1000, 1920, 1080), "bug": (0, 0, 1920, 270)}


def pictures_templates(browser):
    back = backdrop().convert("RGBA")
    label = font(26)
    groups = [(("scorebug",), "templates-scorebugs.png"), (("lower-third",), "templates-lower-thirds.png"),
              (("fullscreen",), "templates-full-screens.png"), (("ticker", "bug"), "templates-tickers-and-bugs.png")]
    sports = {"basketball": set_basketball, "football": set_football, "baseball": set_baseball}
    for cats, name in groups:
        # The standard look's templates; the other looks have pictures of their own (pictures_looks).
        ids = sorted((i for i, t in TEMPLATES.items() if t.get("category") in cats and t.get("look", "bold") == "bold"),
                     key=lambda i: (cats.index(TEMPLATES[i]["category"]), TEMPLATES[i]["name"]))
        tiles = []
        for tid in ids:
            t = TEMPLATES[tid]
            show(type="clear-all")
            if cats == ("scorebug",):
                sports[t.get("sport", "basketball")]()
                use_scorebug(tid)
                act(type="on-air", on=True)
            else:
                act(type="on-air", on=False)
                g = {"id": "tpl-" + tid, "take": 9001, "name": "", "template": tid, "layer": t["layer"], "fields": {}}
                show(type="save", item=g, list="buttons")
                show(type="take", item=g["id"])
            img = back.copy()
            img.alpha_composite(Image.open(io.BytesIO(program_png(browser, 3600))).convert("RGBA"))
            if cats != ("scorebug",):
                show(type="remove", item="tpl-" + tid)
            crop = CROPS.get(t["category"])
            pic = img.convert("RGB").crop(crop) if crop else img.convert("RGB")
            w = 960 if crop else 640
            pic = pic.resize((w, round(pic.size[1] * w / pic.size[0])), Image.LANCZOS)
            card = Image.new("RGB", (w, pic.size[1] + 44), (255, 255, 255))
            ImageDraw.Draw(card).text((2, 6), t["name"], fill=(20, 20, 24), font=label)
            card.paste(pic, (0, 44))
            tiles.append(card)
        if cats == ("scorebug",):
            set_basketball()
        cols = 1 if CROPS.get(cats[0]) else 2
        rows = [tiles[i:i + cols] for i in range(0, len(tiles), cols)]
        width = max(sum(t.size[0] for t in r) + 24 * (len(r) - 1) for r in rows)
        height = sum(max(t.size[1] for t in r) for r in rows) + 20 * (len(rows) - 1)
        sheet = Image.new("RGB", (width, height), (255, 255, 255))
        y = 0
        for r in rows:
            x = 0
            for t in r:
                sheet.paste(t, (x, y))
                x += t.size[0] + 24
            y += max(t.size[1] for t in r) + 20
        sheet.thumbnail((980, 4000), Image.LANCZOS)
        save(sheet, name, colors=256)
    # Back to the show the other pictures have.
    set_basketball()
    act(type="on-air", on=True)
    show(type="take", item="302")
    show(type="take", item="201")
    show(type="cue", item="202")


LOOKS = ["slate", "glass", "edge", "ivory"]


def content_box(png, pad=26):
    """Where a see-through program picture has graphics in it, with some room around."""
    box = png.getchannel("A").point(lambda v: 255 if v > 10 else 0).getbbox()
    x0, y0, x1, y1 = box
    return (max(0, x0 - pad), max(0, y0 - pad), min(png.width, x1 + pad), min(png.height, y1 + pad))


def pictures_looks(browser):
    """Each look's scorebugs, name and title, and matchup with score, on one picture."""
    back = backdrop().convert("RGBA")
    label = font(26)
    sports = {"basketball": set_basketball, "football": set_football, "baseball": set_baseball}
    for look in LOOKS:
        shots = []
        show(type="clear-all")
        act(type="on-air", on=True)
        for sport, setter in sports.items():
            setter()
            use_scorebug(f"{sport}-{look}")
            shots.append((TEMPLATES[f"{sport}-{look}"]["name"], Image.open(io.BytesIO(program_png(browser, 3600))).convert("RGBA")))
        set_basketball()
        act(type="on-air", on=False)
        for tid, fields in ((f"lower-third-name-{look}", {"name": "Dana Price", "title": "Head Coach"}),
                            (f"fullscreen-matchup-score-{look}", {"title": "Varsity Basketball", "homeRecord": "18-3", "awayRecord": "15-6"})):
            g = {"id": "tpl-" + tid, "take": 9001, "name": "", "template": tid, "layer": TEMPLATES[tid]["layer"], "fields": fields}
            show(type="save", item=g, list="buttons")
            show(type="take", item=g["id"])
            shots.append((TEMPLATES[tid]["name"], Image.open(io.BytesIO(program_png(browser, 3600))).convert("RGBA")))
            show(type="clear-all")
            show(type="remove", item=g["id"])
        tiles = []
        for title, png in shots:
            img = back.copy()
            img.alpha_composite(png)
            pic = img.convert("RGB").crop(content_box(png))
            pic = pic.resize((round(pic.size[0] * 0.6), round(pic.size[1] * 0.6)), Image.LANCZOS)
            card = Image.new("RGB", (pic.size[0], pic.size[1] + 44), (255, 255, 255))
            ImageDraw.Draw(card).text((2, 6), title, fill=(20, 20, 24), font=label)
            card.paste(pic, (0, 44))
            tiles.append(card)
        width = max(t.size[0] for t in tiles)
        sheet = Image.new("RGB", (width, sum(t.size[1] for t in tiles) + 20 * (len(tiles) - 1)), (255, 255, 255))
        y = 0
        for t in tiles:
            sheet.paste(t, (0, y))
            y += t.size[1] + 20
        sheet.thumbnail((980, 4000), Image.LANCZOS)
        save(sheet, f"look-{look}.png", colors=256, dither=True)
    # Back to the show the other pictures have.
    set_basketball()
    act(type="on-air", on=True)
    show(type="take", item="302")
    show(type="take", item="201")
    show(type="cue", item="202")


GROUPS = {
    "frame": pictures_frame,
    "show": pictures_show,
    "channels": pictures_channels,
    "game": pictures_game,
    "rosters": pictures_rosters,
    "phone": pictures_phone,
    "outputs": pictures_outputs,
    "reader": pictures_reader,
    "design": pictures_design,
    "templates": pictures_templates,
    "looks": pictures_looks,
    "windows": pictures_windows,
    "account": pictures_account,
    "web": pictures_web,
}


def main():
    want = sys.argv[1:] or list(GROUPS)
    proc = start_server()
    try:
        from playwright.sync_api import sync_playwright
        TEMPLATES.update(invoke("graphics"))
        set_up_show()
        with sync_playwright() as p:
            browser = p.chromium.launch()
            for name in want:
                print(name)
                GROUPS[name](browser)
                set_basketball()
            browser.close()
    finally:
        proc.kill()


if __name__ == "__main__":
    main()
