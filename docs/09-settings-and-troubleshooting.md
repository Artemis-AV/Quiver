# Settings and troubleshooting

## The Settings tab

**Your Artemis AV account**: **Sign in…** to your account, if you want to, and **Sync this Mac with your account** to keep your graphics, scenes and teams the same on all your computers. See [Your account and sync](11-account-and-sync.md).

**Phone control**

- **Let phones and tablets on this network keep score**: turns the [phone page](02-game-day.md#keeping-score-from-a-phone) on and off. When it's off, only this Mac can reach it.
- **Port**: the network port the phone page (and the [Stream Deck commands](02-game-day.md#stream-deck-companion-and-scripts)) use: 18120, unless another app needs it.
- **Link**: the phone page's address. **Copy** copies it; **New link** makes a new one, and phones (and Stream Deck buttons) using the old one stop working.

**NDI**: the NDI runtime Quiver found (its version and where it is), or what's wrong with it, with a button to get NDI Tools. **NDI library** is only for pointing at an NDI runtime in an unusual place; leave it empty.

**RTMP server**: the port RTMP players connect to (1935, the usual one).

**Updates**: the version you have, **Check for updates automatically**, and **Check now**. When there's an update, **Install … and restart** installs it.

**This Mac** (**This PC** on Windows): **Open Quiver when you log in**, and **Show settings folder**, which opens the folder with everything Quiver keeps: its settings, team logos, pictures (`media`), your scenes (`templates`) and a log (`quiver.log`).

**Help**: **Open the guide** opens this guide in your browser.

## Updates

Quiver checks for a new version when it opens and every six hours after that. When there is one, a bar at the top of the window says so, with **What's new** and **Install and restart**. Installing downloads the new version, checks that it's genuine, swaps it in and reopens the app. (On Windows it runs the new installer, which shows its progress and then reopens the app.) The outputs come back by themselves, and so does whatever was on air.

Don't update in the middle of a game: the outputs stop for the few seconds the app takes to restart.

If macOS blocks the update, open **System Settings → Privacy & Security → App Management**, turn on **Quiver**, and install it again.

**Coming from Overlay Studio?** Quiver used to be called Overlay Studio, and it arrives as an ordinary update. The app renames itself in Applications and copies everything from Overlay Studio's settings folder to its own, so your outputs, scenes, rundown, teams and phone link carry on as they were. (Overlay Studio's folder is left as it was.) (If macOS asks about App Management during that update, the switch to turn on is still called **Overlay Studio**.)

## Moving to another Mac

Quit Quiver, and copy the whole settings folder (`~/Library/Application Support/Quiver`) to the same place on the other Mac, then install the app there. Everything comes along: outputs, teams and logos, the show, your scenes and pictures, and the phone link.

Or sign in to your Artemis AV account on both and turn on sync: the show, your scenes and pictures, and the teams come across, and stay the same on both from then on. Outputs and the phone link stay on each computer. See [Your account and sync](11-account-and-sync.md).

To share just a scene, use **Export…** and **Import…** in the designer instead. (On Windows, the folder is `%APPDATA%\Quiver`: see [Where Quiver keeps things](10-windows.md#where-quiver-keeps-things).)

## Troubleshooting

### The graphics aren't on my output

- Is anything on air? The layer lights on the Show tab are red for each layer with something on air, and the Program monitor shows exactly what's going out.
- On the **Outputs** tab, is the output sending (is **NDI**, **SRT**, **RTMP** or **Display** on)? Its status lights should show it working.
- Under the output's **Graphics**, are the layers you want ticked? An output that only shows the scorebug won't show a lower third.
- Is the graphic on the [channel](03-running-the-show.md#channels) the output shows? With more than one channel in use, each rundown row and button shows its channel's tag, and the menu at the start of the output's **Graphics** shows which channel the output shows.
- Is the **Graphics** item's switch on?

### vMix or OBS can't see the NDI output

- On **Settings → NDI**, is there a version? If not, install [NDI Tools](https://ndi.video/tools/) and open Quiver again.
- Are both computers on the same network? NDI finds sources on the local network; it doesn't cross into a different network or a guest Wi-Fi.
- If the Mac's firewall is on, macOS asks the first time whether Quiver may accept incoming connections: click **Allow**. If you clicked **Deny**, open **System Settings → Network → Firewall → Options** and allow Quiver.
- In OBS, NDI needs the DistroAV plugin (and its NDI runtime) installed.

### The graphics have a black (or green) background

NDI keeps the see-through parts see-through, unless **Use the background color on NDI too** is on for that output. SRT, RTMP and HDMI can't carry transparency at all: the see-through parts are filled with the output's **Background** color. Either use NDI, or set the background to chroma green and key it out on your switcher, or use a display with a **Key on** display for a fill-and-key switcher.

### The picture stutters, or the frame rate light is amber

The Mac can't make frames fast enough. Close other apps (especially browsers with video), pick a lower frame rate or a smaller size for outputs that don't need it, or remove web overlays you're not using.

### An SRT receiver can't connect

- The receiver must be the **caller** (vMix: *Caller*; OBS: `?mode=caller` at the end of the address), and Quiver is the listener.
- Check the address and port on the output's card: the receiver opens exactly that.
- With a **Passphrase**, the receiver needs the same one.
- If the status light says the port is in use, pick another **Port**.
- Allow Quiver through the Mac's firewall (see above).

### The display output is on the wrong screen, or black

- Under **Display**, check **Show on**.
- In **System Settings → Displays**, the switcher's display should *extend* the desktop (not mirror it), at the output's size and frame rate.
- The display output fills the whole display it's on. With **Show on** at its first choice, it only uses a second display (never the one with the menu bar); with none connected, its status light says *Connect a second display*.

### Phones can't connect

- The phone must be on the same network as the Mac. Guest Wi-Fi and many school networks keep devices from reaching each other; a phone hotspot or a small travel router for your gear avoids that.
- Is **Settings → Phone control** on?
- Allow Quiver through the Mac's firewall (see above).
- Did someone make a **New link**? Scan the code on the Game tab again.

### The scoreboard reader reads wrong numbers

- Is each box snug around its digits, including every digit the number can have?
- Try the other **Digits** setting (seven-segment or printed), and **Detect** the lean again.
- Is the camera in focus, steady, and not washed out? Lower the camera's exposure if the digits glow into each other.
- Glare or something in the way: move the camera.
- Set a number that keeps misreading to **Buttons** on the Game tab, and click it in by hand.

### A font looks wrong on air

Graphics can only use fonts installed on the Mac running Quiver. Install the font with Font Book, then open the scene in the designer and check the font's name.

### I changed a built-in graphic and want the original back

Open it on the Design tab, select nothing, and click **Go back to the original** at the bottom of the scene's settings.

### Something else

The log in the settings folder (`quiver.log`, **Settings → Show settings folder**) says what Quiver did and what went wrong. It helps when reporting a problem.

Back to [the guide](README.md).
