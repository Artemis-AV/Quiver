# Quiver on Windows

Quiver runs on 64-bit Windows 11, and on Windows 10 from version 1903, as well as on the Mac. Everything works the same on a PC, including the show, the designer, the game, all four kinds of output and the scoreboard reader, and the rest of the guide gives the Windows steps next to the Mac ones. This page covers what you need, which PC to get for running all four channels at once, installing and updating, and the few things that work differently on Windows.

- [What you need](#what-you-need)
- [Which PC to use](#which-pc-to-use)
- [Install](#install)
- [Updates](#updates)
- [Uninstall](#uninstall)
- [What's different on Windows](#whats-different-on-windows)
- [Outputs on Windows](#outputs-on-windows)
- [The scoreboard reader on Windows](#the-scoreboard-reader-on-windows)
- [Where Quiver keeps things](#where-quiver-keeps-things)
- [Troubleshooting on Windows](#troubleshooting-on-windows)

![The Settings tab on Windows](images/windows-settings.png)

## What you need

- A PC with 64-bit Windows 11, or Windows 10 version 1903 or later. For the processor and memory, see [Which PC to use](#which-pc-to-use).
- Microsoft Edge WebView2, which draws the window and the graphics. Windows 11 has it, and the installer gets it if the PC doesn't.
- For NDI: the free [NDI Tools](https://ndi.video/tools/). Quiver finds them by itself; restart it if you install them while it's open.
- For a switcher with HDMI inputs (an ATEM, say): a free HDMI or DisplayPort output on the PC for each display output, and one more for the key if the switcher takes fill and key.
- For phones, NDI receivers, and SRT or RTMP players on other computers: the PC on the same network as them, wired if you can.

## Which PC to use

Any reasonably recent PC runs a scorebug. Running all four channels (**CG 1** to **CG 4**) at once, each on its own output, wants a mid-range PC from the last few years:

| | One output (a scorebug) | All four CGs at 1080p 29.97 | All four CGs at 1080p 59.94 |
| --- | --- | --- | --- |
| **Processor** | 4 cores, 8 threads (Core i3-10100, Ryzen 3 3100 or better) | 6 cores, 12 threads (Core i5-10400, Ryzen 5 3600 or better) | 8 cores, 16 threads (Core i7-10700, Ryzen 7 5700X or better) |
| **Memory** | 8 GB | 16 GB | 16 GB, or 32 GB with vMix or OBS on the same PC |
| **Graphics** | Any with DirectX 11; built-in graphics are fine | Any with DirectX 11; built-in graphics are fine | Built-in graphics from the last few years, or a graphics card |
| **Network** | Wired gigabit Ethernet for NDI | Wired gigabit Ethernet | Wired gigabit Ethernet |
| **Storage** | An SSD | An SSD | An SSD |

The processor matters most. Each output works on its own core, so the more outputs send at once, and the faster their frame rate, the more cores Quiver keeps busy. A **3840 × 2160** output takes about four times the work of a 1920 × 1080 one.

Leave room for the rest of the show: if vMix, OBS or a browser runs on the same PC, go a step up.

### What these are based on

These were measured on a PC with an AMD Ryzen 7 5700X3D (8 cores, 16 threads), 32 GB of memory and an AMD Radeon RX 6650 XT, on Windows 11, with all four CGs on air at once. Each output had NDI on. CG 1 also sent SRT and RTMP, with OBS taking the RTMP stream, and CG 4 also filled an HDMI display. The graphics were moving on three outputs (a ticker crawl, a countdown clock and the scorebug's clock), and the scoreboard reader was reading three printed numbers from a video about eight times a second.

| | All four at 1080p 29.97 | All four at 1080p 59.94 |
| --- | --- | --- |
| Quiver's share of the processor (the whole PC is 100%) | 7–9% | 12–15% |
| Memory, with its web pages | about 750 MB | about 760 MB |
| Every output kept its frame rate | Yes | Yes |

Where the time goes, for each output and each frame (at 29.97 a frame lasts 33 ms; at 59.94, 17 ms):

- **Drawing the graphics**: up to about 2.5 ms, and 2–6 ms for an output with a moving web overlay on top of its graphics.
- **NDI**: about 0.1 ms while the picture is still, and 2–5 ms while graphics move. Only while a receiver is watching.
- **SRT and RTMP**: 4–5 ms at 29.97, and 6–13 ms at 59.94, to turn each frame into H.264 video. Only while someone's watching, and an output's SRT and RTMP share one encoding. On Windows this runs on the processor (the Mac uses Apple's video hardware), so it's the biggest job.

The heaviest case is every output being watched over SRT or RTMP at 59.94. Four encodings at up to 13 ms out of every 17 keep about four cores busy, which is why 59.94 with everything on wants 8 cores. Graphics use wasn't measured; Quiver's own work is almost all on the processor.

### Getting the most out of a PC

- Use **29.97** unless the show runs at 59.94. Half the frames is about half the work.
- SRT and RTMP cost nothing until someone connects. Turn off the ones nobody uses anyway, so a forgotten player doesn't keep an encoding going.
- Plug a laptop in, and set **Settings → System → Power & battery → Power mode** to **Best performance**.
- While an output or the reader is on, Quiver keeps the PC and its displays awake, and asks Windows not to slow it down when its window is in the background.
- Close what you don't need on the show PC: browsers playing video, games, screen recorders.
- Use wired Ethernet for NDI, not Wi-Fi. Each NDI receiver gets its own copy of the picture: up to about 150 Mbit/s at 1080p 59.94 by NDI's own figures, and less at 29.97. Four outputs with one receiver each fit comfortably on gigabit Ethernet; for several receivers on every output, use 2.5 gigabit or a second network card.

When an output can't keep up, the frame rate light on its card on the **Outputs** tab turns amber, and pointing at it says so.

## Install

1. Download the installer from [artemis-av.com/download](https://artemis-av.com/download/) (`Quiver-<version>-windows-x64-setup.exe`) and open it.
2. Windows may say it protected your PC, because the installer isn't signed. Click **More info**, then **Run anyway**.
3. Click through the installer. It installs just for you, so it doesn't need an administrator's password, into `%LOCALAPPDATA%\Quiver`. It adds Quiver to the Start menu, and to the desktop if you leave that ticked at the end. If the PC is missing WebView2, the installer downloads it.
4. Open Quiver. The first time an output, the RTMP server or the phone page starts, Windows Defender Firewall asks whether Quiver may use the network. Allow it on **private networks**, or phones, NDI receivers and players on other computers can't reach it. (Allowing it may need an administrator.)

Then carry on with [Getting started](01-getting-started.md#the-window): from here on, everything is the same as on the Mac.

Test builds can also come as a zip holding **quiver.exe** and **WebView2Loader.dll**, which run from any folder without installing. Keep the two files together. A copy run this way uses the same settings as the installed one, but doesn't update itself.

## Updates

Quiver checks for a new version when it opens and every six hours after that. When there is one, a bar across the top of the window offers **What's new** and **Install and restart**. Installing downloads the new installer and checks that it's genuine, then closes Quiver, installs the new version with a small progress window, and opens it again. The outputs come back by themselves, and so does whatever was on air. It takes a few seconds; don't update in the middle of a game.

You can also download and run a newer installer yourself: it offers to close Quiver if it's open, and keeps everything you've set up. **Settings → Updates → Check now** checks straight away.

Quiver used to be called Overlay Studio. Installing Quiver on a PC with Overlay Studio (or updating from it) removes Overlay Studio, and Quiver copies everything from its settings folder the first time it opens, so everything you set up comes along. If Overlay Studio opened when you signed in, Quiver does instead.

## Uninstall

Open **Settings → Apps → Installed apps**, click **…** next to **Quiver**, and choose **Uninstall**. Your settings, scenes and pictures stay on the PC for next time, unless you tick **Delete the application data** in the uninstaller.

## What's different on Windows

- **Closing the window quits** Quiver and stops the outputs, so leave the window open (minimize it) during a game. On a Mac, closing the window keeps everything running.
- **Keyboard**: **Ctrl** does what **⌘** does on a Mac, and **Alt** what **Option** does. **Ctrl+Z** undoes, **Ctrl+Shift+Z** redoes, **Ctrl+S** saves a scene, and holding **Ctrl** while dragging turns snapping off.
- **Settings → This PC** (instead of *This Mac*): **Open Quiver when you sign in**, and **Show settings folder**.
- **Fonts**: graphics can use any font installed on the PC. To install one, right-click the font file and choose **Install**, or drag it onto **Settings → Personalization → Fonts**, then restart Quiver. If it still doesn't appear in the designer, install it for all users instead (right-click the font file; it may be under **Show more options**).
- **Video files**: the reader plays MP4, MOV, M4V, WMV, AVI and MKV files that Windows can play. HEVC (H.265) video needs Microsoft's *HEVC Video Extensions* from the Microsoft Store.
- **Printed or matrix digits** are read with Windows' own text recognition, which comes with the language Windows is set up in (English included).
- **SRT and RTMP** are encoded by Windows' built-in H.264 encoder on the processor (see [Which PC to use](#which-pc-to-use)).

## Outputs on Windows

Outputs work as [Outputs](04-outputs.md) explains. A few things to know on a PC:

- **NDI**: the NDI sources are named after the PC, like `STUDIO-PC (Graphics)`. **Settings → NDI** shows the version of NDI that Quiver found and where (normally in `C:\Program Files\NDI\NDI 6 Tools\Runtime`).
- **SRT and RTMP**: other computers reach them at the PC's address, which the output's card shows. Windows Firewall must allow Quiver (see [Install](#install)), and the network must be set to private (see [Troubleshooting](#phones-ndi-receivers-or-players-on-other-computers-cant-connect)).
- **Display outputs**: the displays are listed by the names Windows gives them, like *DELL P2314H*. Quiver remembers a display by its make, model and the port it's plugged into, so it finds the same one after a restart as long as it's in the same port.
  - In **Settings → System → Display**, the switcher's display must **Extend these displays** (not duplicate them). Set its **Display resolution** to the output's size, and under **Advanced display**, its refresh rate to the output's frame rate (60 Hz for 59.94 or 60).
  - The output covers the whole display and stays in front of other windows. Left at **The first display that isn't the main one**, it never covers your main display (the one set to **Make this my main display** in Windows' display settings).

## The scoreboard reader on Windows

The reader works as [The scoreboard reader](05-scoreboard-reader.md) explains, with these sources on a PC:

- **Camera or capture card**: USB cameras, USB capture cards (like MiraBox's) and Blackmagic Design cards with their *Desktop Video* driver, which show up as **Blackmagic Design**. Some cards can only be used by one app at a time: if the reader gets no picture from one that vMix or OBS has open, close it there, or have that app send its picture to the reader over NDI.
  - If cameras don't show up, or the reader says Windows isn't letting Quiver use cameras, open **Settings → Privacy & security → Camera** and turn on **Camera access** and **Let desktop apps access your camera**.
  - Some virtual cameras work too, like NDI Tools' **NDI Webcam Video 1** to **4**: right-click the NDI Webcam icon by the clock and pick a source for it. OBS's Virtual Camera doesn't show up here: send OBS's picture over NDI instead.
- **NDI**: pick the source. It can take a few seconds to connect, and the reader says *Waiting for video…* meanwhile.
- **Video file**: see the file types above.

## Where Quiver keeps things

| What | Where |
| --- | --- |
| Settings, teams and logos, the show, your scenes (`templates`), pictures (`media`) and the log | `%APPDATA%\Quiver` |
| The app | `%LOCALAPPDATA%\Quiver` |
| The web pages' working files (nothing you need to keep) | `%LOCALAPPDATA%\com.artemis-av.overlay-relay` |

Paste a path into File Explorer's address bar to open it, or use **Settings → This PC → Show settings folder**.

To move everything to another PC, quit Quiver, copy the whole `%APPDATA%\Quiver` folder to the same place on the other PC, and install Quiver there. Display outputs and cameras may need picking again if the other PC's are different. To share just a scene, use **Export…** and **Import…** in the designer. To keep the show, your scenes and the teams the same on a PC and a Mac (or two PCs), sign in on both and turn on sync: see [Your account and sync](11-account-and-sync.md).

## Troubleshooting on Windows

[Settings and troubleshooting](09-settings-and-troubleshooting.md#troubleshooting) covers problems that aren't about Windows. These are the ones that are.

### Quiver doesn't open, or its window stays blank

Install Microsoft's *WebView2 Evergreen Runtime* from [Microsoft](https://developer.microsoft.com/microsoft-edge/webview2/), then open Quiver again.

### Windows says it protected the PC

Click **More info**, then **Run anyway**. Windows says this about installers that aren't signed.

### Phones, NDI receivers or players on other computers can't connect

- Windows Firewall has to allow Quiver on private networks. If you didn't allow it when Windows asked, search the Start menu for **Allow an app through Windows Firewall**, click **Change settings**, and tick **Private** for Quiver.
- Windows has to treat the network as private. Open **Settings → Network & internet**, click **Ethernet** (or **Wi-Fi** and the network's properties), and set **Network profile type** to **Private network**. On a *Public* network, Windows lets nothing in.
- The other devices have to be on the same network as the PC. Guest Wi-Fi and many school networks keep devices from reaching each other.

### NDI doesn't work

- **Settings → NDI** should show a version. If it says NDI isn't installed, install [NDI Tools](https://ndi.video/tools/) and restart Quiver.
- See the firewall and network steps just above: NDI receivers on other computers need them too.

### The display output says to connect a display, or shows on the wrong one

- *Connect a second display (or an HDMI output) to use as a video output.*: Windows only sees one display. Check the cable, and that the display (or switcher) is on.
- *That display isn't connected.*: the display that was picked has been unplugged, or moved to another port. Pick it again under **Display**.
- In **Settings → System → Display**, the displays must be set to **Extend these displays**. If Windows duplicates them, there's no second display to use.

### A camera or capture card doesn't show up, or shows no picture

- Turn on camera access for desktop apps (see [The scoreboard reader on Windows](#the-scoreboard-reader-on-windows)).
- Close other apps that use the card, or restart Quiver after plugging it in.
- Blackmagic Design cards need the *Desktop Video* driver, and a signal on the input that the card is set to.
- An NDI Webcam with no source picked shows no picture: right-click its icon by the clock and pick one.

### The reader can't open a video file

The reader says Windows couldn't read it: the file is in a format Windows can't play. H.264 video in an MP4 or MOV file always works; HEVC needs the *HEVC Video Extensions* from the Microsoft Store.

### An output's frame rate light is amber

The PC can't make that output's frames fast enough. See [Getting the most out of a PC](#getting-the-most-out-of-a-pc): a lower frame rate, fewer SRT or RTMP viewers, a smaller size for outputs that don't need 1080p, or closing other apps.

### Something else

The log, `quiver.log` in `%APPDATA%\Quiver` (**Settings → This PC → Show settings folder**), says what Quiver did and what went wrong, with the version of Windows and NDI. The one before it is `quiver.old.log`. Send them along when reporting a problem.

Back to [the guide](README.md).
