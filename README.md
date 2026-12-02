# Overlay Studio

A Mac app that renders a web page, like a [Singular.live](https://www.singular.live) output URL or its own basketball scorebug, and sends it out as a video source:

- **NDI with alpha.** Transparent parts of the page stay transparent, so the overlay keys cleanly in vMix, TriCaster, OBS, Wirecast, and other NDI receivers.
- **RTMP from a built-in server.** Players pull `rtmp://<your-mac>:1935/live/<stream-key>`.
- **SRT from a built-in listener.** Receivers connect as callers to `srt://<your-mac>:<port>`, optionally with a passphrase.

RTMP and SRT video have no transparency, so see-through areas are filled with a background color you choose, like chroma green for a keyer. The color can go behind NDI too.

It does the same job as Singular Recast, which is Windows-only. Each output is a separate offscreen Chromium renderer with its own resolution, frame rate and GPU setting. You can run as many outputs as the Mac can handle.

It also has a **Scoreboard**: a basketball scorebug in the style of overlays.uno's "Bold" scorebug, fed live from [ScoreSight](https://github.com/locaal-ai/scoresight) (or any XML or JSON feed), and run from the app window or a phone.

Overlay Studio was called Overlay Relay up to version 1.1.0.

## Install

1. Download `Overlay-Studio-<version>-mac-arm64.zip` from [Releases](https://github.com/Artemis-AV/overlay-studio/releases) and unzip it.
2. Move **Overlay Studio** into **Applications**.
3. Open it. The app isn't notarized by Apple, so the first launch is blocked. Go to **System Settings → Privacy & Security** and choose **Open Anyway**. You only need to do this once.
4. For NDI, install [NDI Tools](https://ndi.video/tools/), which includes the NDI runtime. Overlay Studio finds it automatically. RTMP works without it.

Requires an Apple Silicon Mac running macOS 12 or later.

## Use

- **Add output**: name it (that's the NDI source name), paste the page URL, and pick a resolution and frame rate.
- **Send over NDI**, **Serve over RTMP** and **Serve over SRT** can be on together. RTMP and SRT share one encode, with the output's background color and bitrate. Bitrate defaults to about 0.1 bits per pixel, which is roughly 6 Mbps for 1080p30.
- **Background** is the color behind see-through areas on RTMP and SRT: black, **Chroma green** (`#00FF00`, the green OBS's chroma key looks for by default), or any color. Turn on **Use it on NDI too** to put it behind NDI as well, for receivers and keyers that need a key color instead of transparency.
- **RTMP**: each output has its own stream key on the shared server.
- **SRT**: each output listens on its own UDP port (9000, 9001...). In vMix, add an SRT input in *Caller* mode with the Mac's address and that port; in OBS, add a Media Source with `srt://<mac>:9000?mode=caller`. Several receivers can connect at once. Set a latency (120 ms by default; a receiver asking for more gets more) and, if you like, a passphrase of 10 to 79 characters that receivers must match. With SRT alone, nothing is encoded until a receiver connects.
- **Start / Stop** each output. Live thumbnails show what's being sent. When a receiver puts the NDI source on program or preview, the tile's label turns red or green, like tally on a multiviewer.
- Closing the window keeps outputs running. Quitting the app stops them. **Start when Overlay Studio opens** plus **Open at login** gives you an unattended setup.
- If a page fails to load, the output goes transparent rather than broadcasting an error page, and the app retries with a growing delay. If an output's process stops unexpectedly, the app restarts it.

## Scoreboard

The **Scoreboard** tab runs a basketball scorebug: team logos and colors, scores, period, game clock, and optionally the shot clock, a caption above the bar, and team fouls with a BONUS flag below it.

**With ScoreSight**

1. In ScoreSight, name your boxes `Home Score`, `Away Score`, `Time` and `Period` (and `Shot Clock`, `Home Fouls`, `Away Fouls` if you read them), and turn on its HTTP server.
2. Overlay Studio reads `http://127.0.0.1:18099/xml` five times a second. **Data feed** shows the connection, every box it finds, and which box feeds which field. Pick a different box for any field there.
3. Readings that don't look right (a clock like `5:#`, a score of `abc`, anything ScoreSight marks as failed) are skipped, so the last good value stays on air. By default a score or foul count must read the same twice in a row before it changes, which filters OCR flicker; set that to 1 reading for no delay.

ScoreSight's JSON feed (`/json`) works too, and so does any other XML or JSON feed, from a URL or from a file another app keeps rewriting: fields are listed by name or by path, so map whichever ones carry the values.

**By hand**

Switch any field to **Manual** in the Data feed table, and its controls appear: +1/+2/+3 for scores, fouls up and down, period, and a game clock with start/stop (or the space bar), set, ±1 s and reset. A field the feed doesn't have falls back to its hand-kept value automatically, so you can keep fouls by hand while ScoreSight reads the scores.

**On air**

- **On air** wipes the scorebug in and out. **Caption**, **Fouls & bonus** and **Shot clock** slide their parts in and out.
- Upload team logos (PNG, JPEG, GIF, WebP or SVG) and pick team colors; names shrink to fit.
- **Position and rules**: top, center or bottom, size, nudge, which team foul brings the bonus (5th per quarter by NFHS rules), and the quarter length.

**Getting it out**

- **Add scorebug output…** opens a new output for `http://127.0.0.1:18120/scorebug`. Send it over NDI for transparency, or SRT/RTMP over a background color.
- The same URL works as a browser source in OBS or vMix, from this Mac or (with network access on) another computer.
- **Control from a phone or tablet**: the control panel's phone link opens the same panel on any device on the network. Anyone with the link can change the scoreboard; the graphic itself can be viewed without it.
- Settings → **Scoreboard** sets the port (18120 by default) and whether other devices may connect.

### Command line

The renderer can run without the window, using the same flags as Recast's `cef-ndi`:

```sh
"/Applications/Overlay Studio.app/Contents/MacOS/Overlay Studio" --engine \
  --name "Scorebug" --url "https://app.singular.live/output/.../Output" \
  --width 1920 --height 1080 --fps 29.97 [--group Public] [--disable-gpu] \
  [--rtmp-port 1935 --rtmp-key scorebug] [--srt-port 9000 --srt-latency 120] \
  [--bg "#000000"] [--solid-bg "#00ff00"] [--no-ndi]
```

`--bg` is the color behind see-through areas on RTMP and SRT. `--solid-bg` paints a color behind the page itself, so every feed, NDI included, is opaque.

For an SRT passphrase, set `OR_SRT_PASSPHRASE` in the environment (or pass `--srt-passphrase`, which other users on the Mac can see in `ps`).

Run with `--engine --help` for every option.

## Updates

The app checks this repository's GitHub Releases when it launches and every six hours after that. You can also check from **Settings → Updates**. To install an update, it downloads the release zip, verifies the `.sha256` checksum, bundle ID, version and code signature, swaps the app bundle, and relaunches. Outputs that were live start again automatically.

If macOS blocks the swap, the app explains what happened and shows you the downloaded copy so you can install it by hand. To let future updates through, turn on Overlay Studio under **System Settings → Privacy & Security → App Management**.

For a private repository, add a read-only token under **Settings → Updates**.

**From Overlay Relay**: Overlay Relay updates to Overlay Studio like any other update. On its first launch, the new version renames itself to Overlay Studio in Applications and moves its settings to `~/Library/Application Support/Overlay Studio`, so your outputs, scoreboard and logos come with it. If macOS doesn't allow the rename, it keeps working under the old file name, and you can rename it in Finder. The bundle ID stays `com.artemis-av.overlay-relay`, so macOS permissions and updates carry over.

## Changes and releases

Changes arrive as pull requests. Every pull request and every merge into `main` is built and tested on a Mac: RTMP and SRT pixel checks (SRT with and without a passphrase, received by the SRT project's own tools), an NDI straight-alpha check with a real receiver, the scoreboard from a fake ScoreSight feed to pixels on an output, and UI screenshots. Merging never publishes anything.

### Publishing a release

1. Merge the pull requests that should go out. A pull request that changes the app raises `version` in `package.json`.
2. Double-click **Publish Release.command** (in `~/Developer/Overlay Studio`, or at the top of this repository). It shows the version on `main` and the latest release, and asks you to type `y`.
3. GitHub builds that version on a Mac, runs every test, and publishes the release only if they all pass. The window follows along (about 6 minutes) and ends with the release link. You can close it early; the release still goes out.

Installed copies offer the update within six hours, or right away from **Settings → Updates → Check now**. A version is published once: to publish again, merge a pull request that raises the version.

The command needs Overlay Studio in your Applications folder, because it runs on the app's built-in Node. The first time, it asks for a GitHub token and keeps it in your Keychain as "Overlay Studio releases" (a token saved as "Overlay Relay releases" moves over and keeps working). To make one, go to github.com/settings/personal-access-tokens/new:

- **Name**: Overlay Studio releases
- **Repository access**: Only select repositories, then **overlay-studio**
- **Repository permissions**: **Actions**: Read and write, and **Contents**: Read-only

If GitHub stops accepting the token (for example, once it expires), the command removes it and asks for a new one next time.

## Build from source

```sh
npm ci
npm start            # run the app
npm test             # RTMP, SRT, scoreboard and Publish Release tests (needs ffmpeg on PATH, and an
                     #   SRT receiver: ffmpeg built with libsrt, or `brew install srt`)
SMOKE_DEV=1 node scripts/smoke-test.js   # end-to-end checks without packaging
npm run dist:mac     # dist/Overlay-Studio-<version>-mac-arm64.zip
```

`dist:mac` also works on Linux. There it signs with [`rcodesign`](https://github.com/indygreg/apple-platform-rs) instead of `codesign`.

## How it works

- **Rendering**: Electron's offscreen rendering, with a transparent window (or one filled with the solid background color) and a device scale factor of 1, so pixels match the output size exactly. Each output runs in its own process (`--engine`). Every load and reload gets a fresh offscreen window, because navigating one in place can lose its transparency.
- **NDI**: the NDI runtime is called directly through [koffi](https://koffi.dev), with nothing compiled. Frames move between threads through lock-free triple-buffered shared memory. Chromium's premultiplied alpha is converted to the straight alpha NDI expects. The NDI clock paces sending at the exact frame rate, and nothing is encoded while no receiver is connected.
- **RTMP and SRT**: a bundled static FFmpeg composites the page over the background color and encodes H.264 with VideoToolbox (falling back to x264) plus silent AAC, once; with both on, its tee muxer writes FLV for RTMP and MPEG-TS for SRT. A small play-only RTMP server feeds any number of players, with a GOP cache for instant start. It supports the handshake digest that ffmpeg, OBS and librtmp verify.
- **SRT**: the bundled FFmpeg has no SRT support, so the listener is written in JavaScript and runs in the encoder thread: the HSv5 caller-listener handshake with SYN cookies, timestamp-based delivery with negotiated latency, retransmission on loss reports, ACKACKs for the receiver's round-trip measurement, keepalives, and AES-CTR encryption with the passphrase-derived key (PBKDF2 and RFC 3394 key unwrap, as libsrt does it). It's tested against libsrt receivers, including with 5% packet loss.
- **Scoreboard**: a small web server in the control app serves the scorebug page, the control panel and live updates (server-sent events). Outputs render the scorebug like any other page. Changes need the control key from the control panel's URL.

## Notes

- Page audio isn't sent; the page is muted.
- NDI® is a registered trademark of Vizrt NDI AB. The NDI runtime isn't bundled.
- RTMP and SRT encoding uses FFmpeg, licensed under the GPL; see `THIRD_PARTY_NOTICES.txt` inside the app.
- The scorebug is drawn in HTML and CSS with the Roboto typeface (SIL Open Font License).
