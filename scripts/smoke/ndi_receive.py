"""Receive an NDI source for a while and report its format, some pixels, and
where the test page's moving boxes are at the start and the end, as JSON.

usage: ndi_receive.py <source name suffix> <seconds> <out.png>
(needs: pip install cyndilib numpy pillow)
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


def snapshot(frame):
    """Copy out the frame just received (the only one buffered)."""
    buf = np.empty(frame.get_data_size(), dtype=np.uint8)
    if not frame.fill_p_data(buf):
        return None
    w, h = frame.get_resolution()
    stride = frame.get_line_stride()
    img = buf[: h * stride].reshape(h, stride)[:, : w * 4].reshape(h, w, 4)
    return img.copy(), w, h, stride


def first_x(img, y, want):
    row = img[y]
    for x in range(row.shape[0]):
        b, g, r, a = (int(v) for v in row[x])
        if a > 200 and all(abs(c - w) < 60 for c, w in zip((r, g, b), want)):
            return x
    return None


if source is not None:
    receiver = Receiver(color_format=RecvColorFormat.BGRX_BGRA, bandwidth=RecvBandwidth.highest)
    frame = VideoRecvFrame()
    receiver.set_video_frame(frame)
    receiver.set_source(source)
    first = last = mid = None
    t_first = None
    times = []
    deadline = time.time() + seconds + 20
    while time.time() < deadline:
        got = receiver.receive(ReceiveFrameType.recv_video, 200)
        if got & ReceiveFrameType.recv_video:
            now = time.time()
            times.append(now)
            # cyndilib queues received frames (four at most, then it stops
            # receiving), so take each one off the queue straight away: copy
            # it out when it's wanted, otherwise drop it. Copying every frame
            # would make this receiver, not the sender, set the frame rate.
            if first is None:
                first, t_first = snapshot(frame), now
                if first is None:
                    continue
                result.update({"width": first[1], "height": first[2], "stride": first[3], "fourcc": int(frame.get_fourcc()), "rate": str(frame.get_frame_rate())})
            elif mid is None and now - t_first >= 1.0:
                # A second on: the test page's animations repeat every 3 s.
                mid = snapshot(frame)
            elif now - t_first >= seconds:
                last = snapshot(frame)
                break
            else:
                frame.skip_frames(False)
        elif got & ReceiveFrameType.recv_buffers_full:
            frame.skip_frames(True)
    if last is None:
        last = mid or first
    # NDI's own count of the frames that arrived, which this loop may not
    # have kept up with on a slow runner: the rate the sender delivered.
    t_end = time.time()
    perf = receiver.get_performance_data()["video"]
    total, dropped = int(perf["frames_total"]), int(perf["frames_dropped"])
    result["ndi_frames"] = {"total": total, "dropped": dropped}
    if t_first is not None and total > 1 and t_end > t_first:
        result["delivered_fps"] = round((total - 1) / (t_end - t_first), 1)
    if last is not None:
        img = last[0]

        def rgba(x, y):
            b, g, r, a = (int(v) for v in img[y, x])
            return [r, g, b, a]

        result["frames"] = len(times)
        span = times[-1] - times[0] if len(times) > 1 else 0
        result["fps"] = round((len(times) - 1) / span, 1) if span else 0
        result["pixels"] = {
            "transparent": rgba(100, 450),
            "white": rgba(140, 90),
            "red50": rgba(400, 90),
            "green25": rgba(660, 90),
            "bar": rgba(600, 645),
        }
        later = (mid or last)[0]
        result["js"] = [first_x(first[0], 240, (255, 204, 0)), first_x(later, 240, (255, 204, 0))]
        result["css"] = [first_x(first[0], 360, (0, 224, 255)), first_x(later, 360, (0, 224, 255))]
        Image.fromarray(np.ascontiguousarray(img[:, :, [2, 1, 0, 3]]), "RGBA").save(out_png)
    receiver.disconnect()

finder.close()
print(json.dumps(result))
