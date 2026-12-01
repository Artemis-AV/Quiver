# Overlay Relay

A Mac app that renders a web page, like a [Singular.live](https://www.singular.live) output URL, and sends it out as a video source:

- **NDI with alpha.** Transparent parts of the page stay transparent, so the overlay keys cleanly in vMix, TriCaster, OBS, Wirecast, and other NDI receivers.
- **RTMP from a built-in server.** Players pull `rtmp://<your-mac>:1935/live/<stream-key>`. RTMP has no transparency, so see-through areas are filled with a background color you choose.

It does the same job as Singular Recast, which is Windows-only. Each output is a separate offscreen Chromium renderer with its own resolution, frame rate and GPU setting. You can run as many outputs as the Mac can handle.

## Install

1. Download `Overlay-Relay-<version>-mac-arm64.zip` from [Releases](https://github.com/Artemis-AV/overlay-relay/releases) and unzip it.
2. Move **Overlay Relay** into **Applications**.
3. Open it. The app isn't notarized by Apple, so the first launch is blocked. Go to **System Settings → Privacy & Security** and choose **Open Anyway**. You only need to do this once.
4. For NDI, install [NDI Tools](https://ndi.video/tools/), which includes the NDI runtime. Overlay Relay finds it automatically. RTMP works without it.

Requires an Apple Silicon Mac running macOS 12 or later.

## Use

- **Add output**: name it (that's the NDI source name), paste the page URL, and pick a resolution and frame rate.
- **Send over NDI** and **Serve over RTMP** can be on together. Each RTMP output has its own stream key, background color and bitrate. Bitrate defaults to about 0.1 bits per pixel, which is roughly 6 Mbps for 1080p30.
- **Start / Stop** each output. Live thumbnails show what's being sent. When a receiver puts the NDI source on program or preview, the tile's label turns red or green, like tally on a multiviewer.
- Closing the window keeps outputs running. Quitting the app stops them. **Start when Overlay Relay opens** plus **Open at login** gives you an unattended setup.
- If a page fails to load, the output goes transparent rather than broadcasting an error page, and the app retries with a growing delay. If an output's process stops unexpectedly, the app restarts it.

### Command line

The renderer can run without the window, using the same flags as Recast's `cef-ndi`:

```sh
"/Applications/Overlay Relay.app/Contents/MacOS/Overlay Relay" --engine \
  --name "Scorebug" --url "https://app.singular.live/output/.../Output" \
  --width 1920 --height 1080 --fps 29.97 [--group Public] [--disable-gpu] \
  [--rtmp-port 1935 --rtmp-key scorebug --bg "#000000"] [--no-ndi]
```

Run with `--engine --help` for every option.

## Updates

The app checks this repository's GitHub Releases when it launches and every six hours after that. You can also check from **Settings → Updates**. To install an update, it downloads the release zip, verifies the `.sha256` checksum, bundle ID, version and code signature, swaps the app bundle, and relaunches. Outputs that were live start again automatically.

If macOS blocks the swap, the app explains what happened and shows you the downloaded copy so you can install it by hand. To let future updates through, turn on Overlay Relay under **System Settings → Privacy & Security → App Management**.

To publish a release, do one of these:

- Bump `version` in `package.json` and push to `main`.
- Push a tag like `v1.0.1`. The tag sets the version.
- Run the **Build and release** workflow by hand with **Publish** checked.

The workflow builds the app on a Mac runner and runs the end-to-end tests: an RTMP pixel check, an NDI straight-alpha check with a real receiver, and a UI screenshot. If they pass, it publishes the release. Every other push to `main` is built and tested without publishing.

For a private repository, add a read-only token under **Settings → Updates**.

## Build from source

```sh
npm ci
npm start            # run the app
npm test             # RTMP server tests (needs ffmpeg on PATH)
npm run dist:mac     # dist/Overlay-Relay-<version>-mac-arm64.zip
```

`dist:mac` also works on Linux. There it signs with [`rcodesign`](https://github.com/indygreg/apple-platform-rs) instead of `codesign`.

## How it works

- **Rendering**: Electron's offscreen rendering, with a transparent window and a device scale factor of 1, so pixels match the output size exactly. Each output runs in its own process (`--engine`). Every load and reload gets a fresh offscreen window, because navigating one in place can lose its transparency.
- **NDI**: the NDI runtime is called directly through [koffi](https://koffi.dev), with nothing compiled. Frames move between threads through lock-free triple-buffered shared memory. Chromium's premultiplied alpha is converted to the straight alpha NDI expects. The NDI clock paces sending at the exact frame rate, and nothing is encoded while no receiver is connected.
- **RTMP**: a bundled static FFmpeg composites the page over the background color and encodes H.264 with VideoToolbox (falling back to x264) plus silent AAC. A small play-only RTMP server feeds any number of players, with a GOP cache for instant start. It supports the handshake digest that ffmpeg, OBS and librtmp verify.

## Notes

- Page audio isn't sent; the page is muted.
- NDI® is a registered trademark of Vizrt NDI AB. The NDI runtime isn't bundled.
- RTMP encoding uses FFmpeg, licensed under the GPL; see `THIRD_PARTY_NOTICES.txt` inside the app.
