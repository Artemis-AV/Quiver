# Quiver

Quiver, by Artemis AV, is a Mac and Windows app for live sports graphics, in the spirit of Ross XPression and NewBlue Captivate: graphics made from templates (basketball, football and baseball scorebugs in the style of overlays.uno's "Bold" scorebug, lower thirds, full screens, tickers, sponsor and corner bugs), run from a rundown and buttons with preview and program monitors. It also renders web overlays (like a [Singular.live](https://www.singular.live) or overlays.uno output link), stacks everything into a picture, and sends that out:

- **NDI with alpha**, for vMix, OBS, TriCaster and other NDI apps. See-through parts stay see-through.
- **HDMI into a switcher**: full screen on a display connected to an ATEM or another switcher, over chroma green or any color, with an optional second display carrying the key.
- **SRT** from a built-in listener, and **RTMP** from a built-in server, for encoders and other computers.

It reads the score itself: point a camera or capture card at the gym's scoreboard (or use an NDI source, a recording, or ScoreSight's feed), draw a box around each number, and the scorebug follows the board. Buttons in the app, or on any phone on the network, keep score when there's no board to read.

Other computers on the network can run it too, from a web browser: **web control** gives them the whole window, while the graphics go out from the computer running Quiver.

Quiver is a native app written in Rust, for Apple Silicon Macs and Windows PCs. It was called Overlay Studio, and Overlay Relay before that, when it was an Electron app (up to version 1.2).

**New to it?** [The guide](https://artemis-av.com/guide/) explains everything step by step, from putting the first scorebug on air to designing your own graphics, for someone who's never done either. It's written in [`docs`](docs/README.md), so it reads here on GitHub too.

Questions? Ask the [community](https://artemis-av.com/community/), or see [Support](https://artemis-av.com/support/) for a private answer.

## Install

1. Download Quiver for Mac from [artemis-av.com/download](https://artemis-av.com/download/) (`Quiver-<version>-mac-arm64.zip`, also on [Releases](https://github.com/Artemis-AV/quiver/releases)) and unzip it.
2. Move **Quiver** into **Applications**.
3. Open it. The app isn't notarized by Apple, so the first launch is blocked: go to **System Settings → Privacy & Security** and choose **Open Anyway**. You only need to do this once.
4. For NDI, install [NDI Tools](https://ndi.video/tools/), which includes the NDI runtime. Quiver finds it automatically. Everything else works without it.

Requires an Apple Silicon Mac running macOS 13 or later.

Already using Overlay Studio or Overlay Relay? It updates itself to Quiver like any other update, and keeps everything you set up (see [Updates](#updates)).

**On Windows** (11, or 10 from version 1903; 64-bit), download the installer from [artemis-av.com/download](https://artemis-av.com/download/) (`Quiver-<version>-windows-x64-setup.exe`, also on [Releases](https://github.com/Artemis-AV/quiver/releases)) and run it. It installs for the current user without an administrator password, and adds a Start menu shortcut and an uninstaller. The Windows version does everything the Mac version does, and updates itself the same way, from releases that carry its installer. [Quiver on Windows](https://artemis-av.com/guide/windows/) has the details, including [which PC to use](https://artemis-av.com/guide/windows/#which-pc-to-use) for running all four channels at once.

## The show

The **Show** tab runs the graphics:

- **Preview and Program**: Preview shows the graphic Take puts on air next; Program shows what the outputs are showing.
- **Take** (or the Space bar) puts the next rundown graphic on air and moves down the list. **Clear all** takes everything off. The row of layers shows what's on air on each one; click a layer's × to clear it.
- **Take IDs and the keyboard**, as on XPression: every graphic has a Take ID (up to five digits, in yellow). Type one and press **Enter** to cue that graphic (Fast Recall), then **Enter** takes it and stays on it, and **+** or **Space** takes it and moves down. **−** takes the cued graphic off and **Shift −** takes everything off; **↑** **↓**, **Home** and **End** move the cue, and **E** edits it. **⌨ Keys** (or **?**) lists them all.
- **Rundown**: the graphics you'll take during the game, in order. Click one to make it next, double-click to take it now, and use its buttons to take, clear, move or edit it. A player graphic linked to a team's roster has a menu of players on its row: pick one, and it's cued, ready to take.
- **Buttons**: graphics you turn on and off with a click, like the scorebug, a sponsor bug or a LIVE bug.
- **+ Add** picks a template (narrowed by **Type** and **Style**: pick Lower thirds to see every style's, or Glass to see that look's graphics), then fills in its fields (names, titles, ticker items, sponsor logos) with a live preview. A graphic can clear itself after some seconds, and can be moved or resized.

Graphics sit on six layers, bottom to top: scorebug, corner bug, second bug, ticker, lower third and full screen. Each layer shows one graphic at a time, so taking a lower third replaces the one that was on. Graphics on air stay on air when the app restarts.

**Channels**, like XPression's CG 1 and CG 2, carry different graphics to different places at the same time: the stream and the gym's videoboard, say. There are four, CG 1 to CG 4, each with its own six layers. Each graphic goes to a channel (CG 1 unless you pick another in its editor; the scorebug's is on the Game tab), and each output shows a channel. Once more than one is in use, rundown rows and buttons are tagged with their channel, Program has a tab for each channel (and switches to a graphic's channel when you take it), and the layer lights get a row per channel, each with its own clear. **Clear all** clears every channel.

Templates fill in from the game: team names, colors and logos, the score and the clock (a lower third's stripe follows the home team's color unless you pick one). The templates that come with the app ([all of them, with pictures](https://artemis-av.com/guide/templates/)):

- **Scorebugs** for basketball, football, and baseball and softball, picked and placed on the Game tab.
- **Lower thirds**: Name and title, Clean, Player, Two people, Headline, Score update and Sponsor.
- **Full screens**: Matchup, Matchup with score (the live score, with a status line that follows the game, like *2nd · 4:32* or *Top 5th*, or shows what you type, like *Final*), Starting soon (with a countdown), Starting lineup, Player spotlight, Team stats, Talking points, Score card and Sponsor board.
- **Four more looks** (Slate, Glass, Edge and Ivory), each with a scorebug for every sport, a name and title, and a matchup with score. Changing the sport keeps the scorebug's look.
- **Tickers**: a crawl, and a headline flipper that shows one item at a time.
- **Corner bugs**: Sponsor bug (logos one after another), Text bug (LIVE, REPLAY), Social media, and Clock and countdown.

## Designing graphics

The **Design** tab makes and changes templates (it calls them scenes). Every template that comes with the app was made with it, and [the guide](https://artemis-av.com/guide/designing-graphics/) teaches it from scratch.

- **Scenes**: every scene, by type; the two menus above the list show only one type or one look. **New** starts an empty one and **Duplicate** copies the open one. A built-in scene you change keeps your version, and **Go back to the original** undoes it.
- **Objects**: text, rectangles and shapes, pictures, tickers, rotators, clocks and countdowns, and groups, on the 1920 × 1080 frame. Drag them to move and resize them; the inspector on the right has every setting, from fonts (the five that come with the app, or any installed on the computer) and colors to the game data a text shows, like `{game.home.score}`.
- **Published fields**: the blanks the Show tab fills in for each graphic, like a name and a title.
- **Animation**: how each object comes on and goes off (fades, wipes, slides, pushes, zooms and more), timed on the **scene director** along the bottom. Drag the bars, then play the scene on and off.
- **Undo and redo**, safe areas, and **Export…** and **Import…** to share a scene as a file, pictures included.

**Edit design** in a graphic's editor on the Show tab opens its scene here. Saving a scene changes every graphic made from it, including any on air.

## Game day

The **Game** tab has everything for the game itself ([the guide](https://artemis-av.com/guide/game-day/) has every button):

- **Sport**: basketball, football, baseball or softball. Each has its own buttons and scorebug; the phone page and the reader follow the sport.
- **Teams**: names, colors and logos (click the square to choose an image; right-click it to remove the logo). Names shrink to fit.
- **Rosters**: link each team to a spreadsheet (an Excel workbook, an OpenDocument spreadsheet or a CSV file, with a row per player) and pick its sheet. Player lower thirds and the Player spotlight pick their player from it, and a Starting lineup lists the players marked as starters. Save the spreadsheet and linked graphics change within a second, on air too.
- **Basketball**: +1, +2, +3 and −1, fouls up and down (with a BONUS flag from the 5th team foul), the shot clock (30, 24, 14 and off), and **Set score…** for corrections.
- **Football**: +6, +3, +2, +1 and −1, timeouts, who has the ball, the down and distance (with Goal and 1st & 10), the ball's yard line, a flag, and the play clock (40, 25 and off).
- **Baseball and softball**: runs, the inning and half, balls, strikes and fouls (the count resets for each batter, and a walk or a strikeout ends the at-bat), outs (the third ends the half-inning) and runners on base.
- **Clock**: start and stop, ±1 second, set and reset, and the period or quarter.
- **On the scorebug**: its look (the standard one, Slate, Glass, Edge or Ivory), a caption line, whether fouls and the shot or play clock show, and where the scorebug sits (bottom, top or middle) and its size.
- **Put the scorebug on air** wipes it in; click again to take it off (the same as the scorebug's button on the Show tab). The output preview shows exactly what's being sent.
- **Score from a phone**: scan the code with a phone or tablet on the same Wi-Fi for the same buttons there. Only people with the link can change the score; **Settings → Phone control → New link** cuts off old ones.
- **From a Stream Deck or a script**: the phone link's address also takes commands. POST JSON to `/api/show?key=…` to run the show (`{"type":"take"}`, `{"type":"clear","layer":"lower-third"}`, `{"type":"clear-all"}`, `{"type":"clear-all","channel":2}`; name a graphic by its Take ID with `{"type":"take","item":"12"}`, `{"type":"off","item":"12"}` or `{"type":"cue","item":"12"}`, and move the cue with `{"type":"cue-next"}` and `{"type":"cue-previous"}`) and to `/api/action?key=…` for the score and clock (`{"type":"score","team":"home","delta":2}`, `{"type":"clock","op":"toggle"}`, `{"type":"pitch","result":"strike"}`). Bitfocus Companion's Generic HTTP module can send these from a Stream Deck. [The guide](https://artemis-av.com/guide/game-day/#stream-deck-companion-and-scripts) lists them all.
- **New game** resets the scores, fouls, timeouts, downs, the inning, the count, the period and the clock. **Swap sides** swaps the teams (and the reader's boxes) when they were set up the wrong way round.

On a Mac, closing the window keeps everything running, and **⌘Q** quits and stops the outputs. On Windows, closing the window quits.

## Outputs

Each output on the **Outputs** tab is a picture at one size and frame rate:

- **Graphics**: the show's graphics and any web overlays, stacked (lower in the list is in front). The show's graphics come from a channel (CG 1 unless you pick another), and can be limited to some layers, for an output that should only carry the scorebug, say. **+ Graphics** adds another channel to the same output. Paste an overlay's output link as a web overlay. Each has a switch to show or hide it on that output, which takes effect right away.
- **Send to**, any together:
  - **NDI**: shows up on the network under the output's name, with transparency.
  - **SRT**: receivers open `srt://<this computer>:<port>` as callers (in vMix, an SRT input in Caller mode; in OBS, a Media Source with `srt://<computer>:9000?mode=caller`). Set the latency (120 ms by default) and, if you like, a passphrase of 10 to 79 characters. Several receivers can connect at once.
  - **RTMP**: players open `rtmp://<this computer>:1935/live/<stream key>`.
  - **Display**: full screen on a display, such as an HDMI output into an ATEM. Pick a second display under **Key on** for a switcher's fill + key inputs.
- **Background**: fills the see-through parts on SRT, RTMP and the display (and on NDI too, if you turn that on). Pick **chroma green** to key it out on an ATEM.
- **Quality**: SRT and RTMP are encoded by the system's H.264 encoder (VideoToolbox's hardware encoder on a Mac, Media Foundation's on Windows) at about 0.1 bits per pixel (roughly 6 Mbps at 1080p30) unless you set a bitrate. Nothing is encoded while no one is watching.

The status lights show how many receivers are watching each output, and explain anything that's wrong (a port in use, no NDI runtime, a page that won't load). Next to them is the frame rate going out, which turns amber if the computer can't keep up.

While any output or the reader is running, the computer doesn't sleep and its displays stay on, so a display output into a switcher never goes dark.

## Scoreboard reader

The **Scoreboard reader** tab reads the score off the gym's scoreboard:

1. Pick where the video comes from: a **camera or capture card**, an **NDI** source, or a **video file** (handy for setting up before the game). Then turn the reader on.
2. Click a number in the list (the scores, the clock and the rest of the sport's numbers: fouls, downs, the count…), then drag a box around it on the video. Move or resize boxes any time.
3. Seven-segment boards (LED or bulb, red, amber or white) are read segment by segment. For printed numbers, LED matrices or video boards, set a box's digits to **Printed or matrix**, which uses the system's text recognition (Apple's Vision on a Mac, Windows' own on a PC). Slanted digits are straightened automatically; **Detect** measures the lean again.

Each number shows what the reader sees and what goes on air. The **Picture** settings, one set for the whole board (high contrast, invert, black and white levels, italic correction, pixel connectivity, erode and dilate), fine-tune a board the reader doesn't get right on its own, and **Show what the reader sees** shows the whole picture in black and white, with each box tinted over it. The levels are automatic until you move one. The reader reads up to 30 times a second, every frame of most cameras, and a changed score, foul count or period must read the same twice before it goes on air, which filters out misreads. On the **Game** tab, **Where the numbers come from** switches any number between **Auto** (the scoreboard when it has a reading, your buttons otherwise) and **Buttons** only.

**ScoreSight or another data feed**: pick **ScoreSight or data feed** as the source to read `http://127.0.0.1:18099/xml` (ScoreSight's HTTP feed) or any XML or JSON feed, and map its field names to the scorebug's numbers. Readings ScoreSight marks as failed are skipped.

## Web control

**Settings → Web control** lets other computers on the network run Quiver in a web browser, with the whole window: run the show, keep score, design graphics, set up outputs and the reader. Everything happens on the computer running Quiver, and the graphics go out from it. It's off until it's turned on, and it has a link and an access code of its own (the phone link can't open it). **New link** signs every browser out. Files come from the browser's computer (logos, pictures, roster spreadsheets, scenes and videos for the reader are uploaded), exports download to it, and several people can use it at once. Turning web control on and off, the port, opening at login, the settings folder and installing updates stay on the computer running Quiver. See [the guide](https://artemis-av.com/guide/web-control/).

It's served with the phone controls, on the same port, under `/app` (`crates/studio-engine/src/web.rs`). The window's own files are served as they are, with `web.js` in front of them. It sends each of the window's commands to `/app/api/…`, where the engine runs them as the app's window would, and it turns the window's file dialogs into uploads and downloads. Signing in sets an HttpOnly, SameSite=Strict cookie, and every change also needs a header a page from another site can't send. It's plain HTTP, for trusted networks.

## Web overlays

Web overlays are rendered by the system's own web engine (WebKit, in a hidden window behind the desktop, on a Mac; WebView2, off screen, on Windows) and captured with transparency at the output's frame rate. Animations driven by script (like Singular's) are captured as they play; CSS animations and transitions are stepped from script, so they show too. A page that isn't changing costs almost nothing. Page audio isn't sent.

## Your account and sync

Signing in is optional. **Settings → Your Artemis AV account → Sign in…** opens artemis-av.com, where the person allows this computer, signed in as themselves (Quiver never sees their password, and gets a key that's only good for syncing). With **Sync** on, the show's rundown and buttons, the scorebug's settings, scenes made or changed in the designer, pictures, and the teams and scorebug's look are kept in the account's library and on every computer signed in to it. Outputs, the phone link, the reader and the game itself stay on each computer. Each account keeps up to 250 MB. See [the guide](https://artemis-av.com/guide/account-and-sync/).

The library is a list of items, each a file by its SHA-256 (`crates/studio-core/src/library.rs`). Each computer keeps the list it last agreed with the account on (`sync.json` in the data folder) and syncs a couple of seconds after a change and every 20 seconds: it takes the account's changes, merges the show graphic by graphic when both sides changed it (keeping the other version as a copy when both changed the same graphic), keeps both versions of a scene changed on both sides, then sends its own (`crates/studio-engine/src/sync.rs`). The list only replaces the revision it was made from, so two computers syncing at once can't lose each other's changes. The key is in `account.json`, readable only by the person, and isn't synced. The website's side (`/link` and `/api/quiver/…`) is in the website's repository; set `QUIVER_ACCOUNT_SERVER` to use another server (one running on your computer, say).

## Updates

The app checks this repository's releases when it opens and every six hours, and offers the update at the top of the window; you can also check from **Settings → Updates**. Installing downloads the release, checks its checksum, bundle ID, version and code signature, swaps the app in place and reopens it.

On Windows, it downloads the release's `Quiver-<version>-windows-x64-setup.exe`, checks it against its `.sha256`, and as the app quits runs it with a progress bar and no questions (`/P /R /UPDATE`), which installs over the old copy and reopens the app. Windows only sees releases that carry the installer, so the Mac-only releases before it don't show up there.

To try an update without publishing one, set `updates.repo` in `settings.json` to the full path of a folder holding a `releases.json` (a list in GitHub's format, whose download links can be file names in that folder) and the files it names.

**From Overlay Studio**: Quiver arrives as a normal update. On its first launch it renames itself to Quiver in Applications and copies Overlay Studio's settings folder to its own (`~/Library/Application Support/Quiver`, or `%APPDATA%\Quiver` on Windows), so your outputs, scenes, rundown, teams and phone link stay as they were. The old folder is left as it was. On Windows the installer removes the old Overlay Studio copy, and opening at sign-in carries over.

**From Overlay Relay**: the same update renames it to Quiver and brings over your outputs, scoreboard, teams, logos and phone link. Outputs that showed the old scorebug page now use the built-in scorebug. If ScoreSight was feeding the old scoreboard, the reader keeps reading its feed.

The bundle ID stays `com.artemis-av.overlay-relay`, so macOS permissions carry over. Every earlier version's updater takes any release file ending in `-mac-arm64.zip` with an app inside, so `Quiver-<version>-mac-arm64.zip` reaches them all.

If macOS blocks the swap, turn on Quiver (or the old name, before the update) under **System Settings → Privacy & Security → App Management** and update again.

## Changes and releases

Changes arrive as pull requests. Every pull request and every merge into `main` is built and tested on a Mac. That covers the engine and streaming tests, then the built app end to end. A real NDI receiver checks straight alpha, FFmpeg and SRT's own tools pull SRT and RTMP, a screenshot checks the display output, and the reader reads a recorded scoreboard. The checks that the updaters in Overlay Relay 1.2.0 and Overlay Studio 2.1.0 make are run against the new build, which must then rename itself to Quiver and keep the old settings. The Windows installer is built too, and installed, to check that the app it puts in place reports the right version. Merging never publishes anything.

### Publishing a release

Releases are published by the maintainer, from GitHub: **Actions → Build and release → Run workflow** on `main`, with **Publish a release** checked and the version typed in. GitHub builds that version on a Mac and on Windows, runs every test, and publishes the release, with the Mac app and the Windows installer, only if they all pass.

Installed copies offer the update within six hours, or right away from **Settings → Updates → Check now**.

## Build from source

Needs [Rust](https://rustup.rs) and, for the app, Node (for the Tauri command line) on an Apple Silicon Mac.

```sh
cargo test --release                              # engine, streaming, reader and scorebug tests
cd app && npx @tauri-apps/cli@2 build --bundles app   # target/release/bundle/macos/Quiver.app
python3 scripts/smoke_test.py "target/release/bundle/macos/Quiver.app"   # end to end
```

The streaming tests need `ffmpeg` and `srt-live-transmit` (`brew install ffmpeg srt`); they skip what isn't installed. Everything but the app itself also builds and tests on Linux.

The window also runs in an ordinary browser against the real engine, with no Mac needed: `cargo run --release -p studio-engine --example ui_server`, then open http://127.0.0.1:18700/. The guide's pictures are made from it: `python3 scripts/docs_pictures.py` (it needs Playwright; see the script).

It also builds for Windows 11 and 10 (x64, tested on 11), where everything works: outputs (NDI, SRT, RTMP and displays), web overlays, the reader with cameras, capture cards and video files, and text recognition. Settings live in `%APPDATA%\Quiver`. It cross-builds with MinGW: `cargo build --release -p quiver --target x86_64-pc-windows-gnu`, with `x86_64-w64-mingw32-gcc` as the linker (and `x86_64-w64-mingw32-g++`, `-ar` and `-windres` for the C, C++ and resource parts). The installer is Tauri's (NSIS, set up in `app/tauri.windows.conf.json`, with Quiver's additions in `app/windows/installer-hooks.nsh`): on Windows, `cd app && npx @tauri-apps/cli@2 build` makes `target/release/bundle/nsis/Quiver_<version>_x64-setup.exe`. From Linux, with NSIS installed (`apt install nsis`) and the MinGW variables set, `npx @tauri-apps/cli@2 build --target x86_64-pc-windows-gnu` does the same under `target/x86_64-pc-windows-gnu/`; a GNU build needs `WebView2Loader.dll` next to the exe, and the installer puts it there. The Windows code (`crates/studio-win`) only builds for Windows, apart from its plain helpers, which test everywhere.

## How it works

- **Engine** (`crates/studio-engine`): each output runs on its own thread at its frame rate. A frame is put together only when something changed; outputs keep getting the last one.
- **Show** (`crates/studio-core/src/playout.rs`): the rundown, buttons, channels and layers, and what's on air on each. Each output's page follows one channel (`program.html?channel=2`).
- **Graphics** (`app/ui/gfx`): templates are JSON (positioned text, shapes, pictures, tickers and rotators, with bindings like `{game.home.score}` and in, out and change animations), drawn as animated HTML by a small runtime (`ogfx.js`). The same runtime draws the app's monitors and the page each output captures through WebKit (WebView2 on Windows); that page follows the show over events from the engine's graphics server, which only this computer can reach (`crates/studio-engine/src/gfx.rs`).
- **Frames** (`crates/studio-render`): the captured pages are stacked, and each output gets the format it needs (straight alpha for NDI, the background color for encoders and displays, and black and white for a key).
- **SRT and RTMP** (`crates/studio-stream`): an MPEG-TS muxer and an SRT listener (the HSv5 handshake with SYN cookies, timestamp-based delivery, retransmission, keepalives and passphrase encryption, as libsrt does them; tested against libsrt receivers, including with 5% packet loss), and a play-only RTMP server with a GOP cache and the handshake digest FFmpeg and OBS check. Both carry H.264 from VideoToolbox (Media Foundation on Windows) and a silent AAC track.
- **Reader** (`crates/studio-reader`): finds the digits in each box, splits them into cells (and colons and decimal points), and reads each cell from which of its seven segments are lit, judging lit against the board's brightest numbers so unlit segments that still glow faintly don't count.
- **Mac** (`crates/studio-mac`): VideoToolbox, NDI through whichever runtime is installed (nothing NDI is bundled), display outputs, web overlays through WebKit, cameras and video files through AVFoundation, and Vision for printed digits.
- **Windows** (`crates/studio-win`): what the Mac does with its frameworks, done with Windows' own. That means Media Foundation's H.264 encoder, web pages in off-screen WebView2 views captured with Windows Graphics Capture, display outputs as borderless windows over a monitor, cameras, capture cards and video files through Media Foundation's source reader, Windows' text recognition for printed digits (each box goes in a few times over, as black on white, since it misses lone numbers), DirectWrite's font list, a power request while live, and the Run key for opening at sign-in. NDI uses the Mac's loader, which also knows where NDI Tools installs the runtime on Windows.
- **Account and sync** (`crates/studio-engine/src/account.rs`, `cloud.rs`, `sync.rs`): signing in through the website with a code, and syncing the show, scenes, pictures and teams with the account's library in the background.
- **App** (`app/`): a Tauri window around the engine; phones use the same engine through its small web server, and so do other computers' browsers, with web control. `app/src/platform.rs` connects the engine to the Mac layer, and `app/src/platform_windows.rs` to the Windows one.

## Notes

- Artemis AV is Artemis Audio Visual LLC. Quiver is open source, under the MIT license in `LICENSE`.
- NDI® is a registered trademark of Vizrt NDI AB. The NDI runtime isn't bundled.
- The graphics use the Roboto, Barlow Condensed, Montserrat, Saira and Antonio typefaces (SIL Open Font License; the licenses are in `app/ui/gfx/fonts`).
