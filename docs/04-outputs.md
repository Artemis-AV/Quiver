# Outputs

An **output** is a picture Quiver sends out. It carries the show's graphics (and any web overlays) at one size and frame rate, and it can go to any of these:

- **NDI**: over your network, with transparency, into vMix, OBS, a TriCaster, Wirecast or any other NDI app. The easiest way in.
- **SRT**: a video stream other computers and encoders pull over the network.
- **RTMP**: a video stream players and encoders pull from the computer.
- **Display**: full screen on a display connected to the computer, like an HDMI cable into an ATEM or another video switcher.

One output can do all four at once, and you can have as many outputs as you like. For example, you could have one with every graphic for the broadcast, one with only the scorebug for a TV in the lobby, and one for the gym's videoboard with graphics of its own (on another [channel](03-running-the-show.md#channels)).

![An output](images/outputs.png)

## Adding an output

1. Click the **Outputs** tab, then **+ New output**.
2. Change its name at the top of the card (click "Feed 1" and type). NDI apps list the output under this name.
3. Set the **Picture**: its size and frame rate.
   - **1920 × 1080** (1080p, the usual), **1280 × 720** (720p), **3840 × 2160** (4K), **1080 × 1920** (vertical, for phones and social media), or **Other size**.
   - The frame rate should match your show: **29.97** or **59.94** in North America, **25** or **50** in most other places.
4. Under **Send to**, turn on where it goes (each is explained below).
5. Click **Add output**.

To change an output later, change what you like and click **Save changes** (or **Undo changes** to go back). **Remove** deletes it.

## What's in the picture

Under **Graphics** is what the output shows, as a list:

- **Graphics** (the show's graphics) is usually all you need.
  - Its menu (**CG 1**) picks which [channel](03-running-the-show.md#channels) it shows. Leave it on CG 1 unless you're sending different graphics to different places: then give each place's output its own channel, like **CG 2** for a videoboard.
  - Its tick boxes choose which [layers](03-running-the-show.md#layers) this output shows: untick everything but **Scorebug** for an output that only ever shows the scorebug.
- **+ Graphics** adds another channel's graphics, for an output that shows two: say, a videoboard showing CG 2's graphics in front of CG 1's scorebug (tick only **Scorebug** on the CG 1 item). It's there while the output doesn't show every channel.
- **+ Web overlay** adds a web page, such as an overlay's output link from Singular.live or overlays.uno. Paste the link into the box. The page is drawn with its transparency, animations and all.
- Lower in the list is in front. **↑** and **↓** move an item, and **×** removes it.
- The switch on each item shows or hides it on this output, straight away, without saving.

## Send to

### NDI

Turn on **NDI**, and the output shows up on your network as a source named after your computer and the output (like *STUDIO-MAC (Graphics)*, or *STUDIO-PC (Graphics)* on Windows). The see-through parts stay see-through.

- **vMix**: **Add Input → NDI / Desktop Capture**, and pick it. Put it above your cameras (or use it as an overlay).
- **OBS**: install the DistroAV plugin, then add an **NDI Source** and pick it. Put it above your camera sources.
- **TriCaster** and others: add it as a network source, and key it over your cameras.

NDI needs the free [NDI Tools](https://ndi.video/tools/) for Mac or Windows installed on the computer (Quiver uses its NDI runtime). If it's missing, the card says so, with a link. **Settings → NDI** shows the version Quiver found.

On Windows, receivers on other computers can only connect if Windows Defender Firewall allows Quiver on private networks and the network is set to private. This goes for SRT, RTMP and phones too; see [Quiver on Windows](10-windows.md#phones-ndi-receivers-or-players-on-other-computers-cant-connect).

**Use the background color on NDI too** sends a solid background instead of transparency (see [Background](#background)).

### SRT

SRT sends a compressed video stream over the network that holds up well on busy or unreliable networks. Receivers connect to the computer:

- **Port**: the network port receivers connect to (9000 for the first output).
- **Latency**: how long receivers wait for lost pieces to be sent again (120 ms is a good start; raise it on a poor network).
- **Passphrase** (optional): 10 to 79 characters. Receivers then need it too.

The card shows the address receivers open, like `srt://192.168.1.20:9000`, *as caller*. In vMix, add an **SRT** input in **Caller** mode with that address and port. In OBS, add a **Media Source**, untick **Local File**, and use `srt://192.168.1.20:9000?mode=caller`. Several receivers can connect at once.

SRT and RTMP can't carry transparency, so the see-through parts are filled with the [background color](#background).

### RTMP

RTMP sends a compressed stream that players and encoders pull from the computer:

- **Stream key**: the last part of the address (it's made from the output's name if you leave it empty).

The card shows the address to open, like `rtmp://192.168.1.20:1935/live/graphics`. The RTMP server's port (1935) is in **Settings → RTMP server**.

### Display (HDMI into a switcher)

**Display** puts the output full screen on a display connected to the computer, for example the computer's HDMI output connected to an input on an ATEM switcher.

- **Show on**: which display. **The first display that isn't the main one** is usually right.
- **Key on**: for a switcher's *fill and key* inputs, pick a second display. It shows the key: white where the graphics are, black where they aren't, and gray where they're partly see-through. On the switcher, set up a key with the first display as the fill and the second as the key.

Without a key output, use a [background color](#background) the switcher can key out: **chroma green** on an ATEM, with a chroma key on that input.

The computer treats the switcher like a monitor.

- **On a Mac**, in **System Settings → Displays**, set it to *Extend* (not *Mirror*) and to the output's size and frame rate.
- **On Windows**, in **Settings → System → Display**, choose **Extend these displays** (not *Duplicate*). Set the switcher's **Display resolution** to the output's size, and under **Advanced display**, set its refresh rate to the output's frame rate (60 Hz for 59.94 or 60).

## Background

**Background** fills the see-through parts of the picture on SRT, RTMP and the display (and on NDI too, if you turn that on). Pick black, **chroma green**, blue, white, or any color with the color picker. Chroma green is for keying the graphics out on a switcher.

## Quality

SRT and RTMP are compressed (H.264) by the computer's built-in video encoder. On a Mac that's Apple's video hardware; on Windows it runs on the processor (see [Which PC to use](10-windows.md#which-pc-to-use)). **Auto** picks a bitrate for the picture size (about 6 Mbps at 1080p30), or type one in kbps. Nothing is compressed while no one's watching.

## Status lights

Each output has lights next to its name (and the Game tab shows the first output's):

- **NDI 1**, **SRT 2**, **RTMP 0**: how many receivers are watching. The light is green while someone's watching.
- **NDI: problem** (an amber light) means something's wrong. Hover over it to read what, like a port another app is using, no NDI runtime, or a web overlay that won't load.
- **30.0 fps**: the frames going out each second. Its light turns amber when the computer can't keep up. Close other apps, or pick a smaller size or a lower frame rate.

The **0 watching** light at the top of the window adds up every output, and turns amber when any output has a problem.

While any output (or the scoreboard reader) is running, the computer doesn't go to sleep and its displays stay on, so a display output into a switcher never goes dark.

## Web overlays

Web overlays are web pages drawn by the computer's own web engine (on a Mac, the one Safari uses, in a hidden window; on Windows, Microsoft Edge's WebView2, off screen), and captured with their transparency at the output's frame rate. Animations play as they would in a browser. Pages that don't change cost almost nothing. Their sound isn't sent.

Next: [The scoreboard reader](05-scoreboard-reader.md).
