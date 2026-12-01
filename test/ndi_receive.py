"""Receive a few frames from an NDI source and report format and pixel values as JSON.

Used by scripts/smoke-test.js (needs: pip install cyndilib numpy pillow).
usage: ndi_receive.py <source name> <seconds> <out.png>
"""
import json
import sys
import time

import numpy as np
from PIL import Image
from cyndilib.finder import Finder
from cyndilib.receiver import Receiver, ReceiveFrameType
from cyndilib.video_frame import VideoRecvFrame
from cyndilib.wrapper.ndi_recv import RecvBandwidth, RecvColorFormat

target, seconds, out_png = sys.argv[1], float(sys.argv[2]), sys.argv[3]
result = {"found": False}

finder = Finder(extra_ips="127.0.0.1")
finder.open()
source = None
start = time.time()
while time.time() - start < 30 and source is None:
    finder.wait_for_sources(1.0)
    finder.update_sources()
    for name in finder.get_source_names():
        if name.endswith("(" + target + ")"):
            source = finder.get_source(name)
            result["found"] = True
            result["source"] = name

if source is not None:
    receiver = Receiver(color_format=RecvColorFormat.BGRX_BGRA, bandwidth=RecvBandwidth.highest)
    frame = VideoRecvFrame()
    receiver.set_video_frame(frame)
    receiver.set_source(source)
    data = None
    first = None
    count = 0
    deadline = time.time() + seconds + 15
    while time.time() < deadline:
        if receiver.receive(ReceiveFrameType.recv_video, 1000) & ReceiveFrameType.recv_video:
            now = time.time()
            first = first or now
            count += 1
            buf = np.empty(frame.get_data_size(), dtype=np.uint8)
            frame.fill_p_data(buf)
            data = buf
            info = {
                "width": frame.get_resolution()[0],
                "height": frame.get_resolution()[1],
                "fourcc": int(frame.get_fourcc()),
                "rate": str(frame.get_frame_rate()),
                "stride": frame.get_line_stride(),
            }
            if now - first >= seconds:
                break
    if data is not None:
        w, h, stride = info["width"], info["height"], info["stride"]
        img = data[: h * stride].reshape(h, stride)[:, : w * 4].reshape(h, w, 4)

        def rgba(x, y):
            b, g, r, a = (int(v) for v in img[y, x])
            return [r, g, b, a]

        result.update(info)
        result["frames"] = count
        result["pixels"] = {
            "transparent": rgba(100, 400),
            "white": rgba(140, 90),
            "red50": rgba(400, 90),
            "green25": rgba(660, 90),
        }
        Image.fromarray(np.ascontiguousarray(img[:, :, [2, 1, 0, 3]]), "RGBA").save(out_png)
    receiver.disconnect()

finder.close()
print(json.dumps(result))
