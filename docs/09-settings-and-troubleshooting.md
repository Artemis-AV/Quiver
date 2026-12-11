# Settings and troubleshooting

## The Settings tab

**Your Artemis AV account**: **Sign in…** to your account, if you want to, and **Sync this Mac with your account** (**this PC** on Windows) to keep your graphics, scenes and teams the same on all your computers. See [Your account and sync](11-account-and-sync.md).

**Phone control**

- **Let phones and tablets on this network keep score**: turns the [phone page](02-game-day.md#keeping-score-from-a-phone) on and off. When it's off, only this computer can reach it.
- **Port**: the network port the phone page (and the [Stream Deck commands](02-game-day.md#stream-deck-companion-and-scripts)) use. It's 18120, unless another app needs it.
- **Link**: the phone page's address. **Copy** copies it; **New link** makes a new one, and phones (and Stream Deck buttons) using the old one stop working.

**Web control**: **Let other computers on this network run Quiver in a web browser** turns [web control](12-web-control.md) on and off. When it's on, the card shows the **Link** and **Access code** other computers sign in with, **New link** (which signs every browser out), and **Using it now**, the computers using it. It uses the phone control port.

**NDI**: the NDI runtime Quiver found (its version and where it is), or what's wrong with it, with a button to get NDI Tools. **NDI library** is only for pointing at an NDI runtime in an unusual place; leave it empty.

**RTMP server**: the port RTMP players connect to (1935, the usual one).

**Updates**: the version you have, **Check for updates automatically**, and **Check now**. When there's an update, **Install … and restart** installs it.

**This Mac** (**This PC** on Windows): **Open Quiver when you log in** (**when you sign in** on Windows), and **Show settings folder**. With web control, this card only shows on the computer running Quiver. That folder holds everything Quiver keeps, including its settings, team logos, pictures (`media`), your scenes (`templates`) and a log (`quiver.log`).

**Help**: **Open the guide** opens this guide in your browser.

## Updates

Quiver checks for a new version when it opens and every six hours after that. When there is one, a bar at the top of the window says so, with **What's new** and **Install and restart**. Installing downloads the new version, checks that it's genuine, swaps it in and reopens the app. (On Windows it runs the new installer, which shows its progress and then reopens the app.) The outputs come back by themselves, and so does whatever was on air.

Don't update in the middle of a game: the outputs stop for the few seconds the app takes to restart.

If macOS blocks the update, open **System Settings → Privacy & Security → App Management**, turn on **Quiver**, and install it again. On Windows, if an update won't install, download the installer from [artemis-av.com/download](https://artemis-av.com/download/) and run it. It keeps everything you've set up.

**Coming from Overlay Studio?** Quiver used to be called Overlay Studio, and it arrives as an ordinary update. It copies everything from Overlay Studio's settings folder to its own, so your outputs, scenes, rundown, teams and phone link carry on as they were, and Overlay Studio's folder is left as it was. On a Mac, the app renames itself in Applications (if macOS asks about App Management during that update, the switch to turn on is still called **Overlay Studio**). On Windows, installing Quiver removes Overlay Studio.

## Moving to another computer

Quit Quiver, copy the whole settings folder to the same place on the other computer, and install the app there. The folder is `~/Library/Application Support/Quiver` on a Mac, and `%APPDATA%\Quiver` on Windows. Everything comes along, including the outputs, teams and logos, the show, your scenes and pictures, and the phone link. Display outputs and cameras may need picking again if the other computer has different ones. [Roster spreadsheets](02-game-day.md#rosters-from-a-spreadsheet) need linking again too, unless they're in the same place on the other computer.

Or sign in to your Artemis AV account on both (a Mac and a PC work too) and turn on sync. The show, your scenes and pictures, and the teams come across, and stay the same on both from then on. Outputs and the phone link stay on each computer. See [Your account and sync](11-account-and-sync.md).

To share just a scene, use **Export…** and **Import…** in the designer instead.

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
- On a Mac with the firewall on, macOS asks the first time whether Quiver may accept incoming connections. Click **Allow**. If you clicked **Deny**, open **System Settings → Network → Firewall → Options** and allow Quiver.
- On Windows, Windows Defender Firewall must allow Quiver on private networks, and the network must be set to private. See [Quiver on Windows](10-windows.md#phones-ndi-receivers-or-players-on-other-computers-cant-connect).
- In OBS, NDI needs the DistroAV plugin (and its NDI runtime) installed.

### The graphics have a black (or green) background

NDI keeps the see-through parts see-through, unless **Use the background color on NDI too** is on for that output. SRT, RTMP and HDMI can't carry transparency at all: the see-through parts are filled with the output's **Background** color. Either use NDI, or set the background to chroma green and key it out on your switcher, or use a display with a **Key on** display for a fill-and-key switcher.

### The picture stutters, or the frame rate light is amber

The computer can't make frames fast enough. Close other apps (especially browsers with video), pick a lower frame rate or a smaller size for outputs that don't need it, or remove web overlays you're not using. On a PC, see [Getting the most out of a PC](10-windows.md#getting-the-most-out-of-a-pc).

### An SRT receiver can't connect

- The receiver must be the **caller** (*Caller* mode in vMix, or `?mode=caller` at the end of the address in OBS), and Quiver is the listener.
- Check the address and port on the output's card: the receiver opens exactly that.
- With a **Passphrase**, the receiver needs the same one.
- If the status light says the port is in use, pick another **Port**.
- Allow Quiver through the firewall (see above).

### The display output is on the wrong screen, or black

- Under **Display**, check **Show on**.
- On a Mac, in **System Settings → Displays**, the switcher's display should *extend* the desktop (not mirror it), at the output's size and frame rate. On Windows, in **Settings → System → Display**, choose **Extend these displays**, and set the switcher's resolution and refresh rate to the output's size and frame rate.
- The display output fills the whole display it's on. With **Show on** at its first choice, it only uses a second display (never the main one); with none connected, its status light says *Connect a second display*.

### Phones can't connect

- The phone must be on the same network as the computer. Guest Wi-Fi and many school networks keep devices from reaching each other; a phone hotspot or a small travel router for your gear avoids that.
- Is **Settings → Phone control** on?
- Allow Quiver through the firewall (see [vMix or OBS can't see the NDI output](#vmix-or-obs-cant-see-the-ndi-output)).
- Did someone make a **New link**? Scan the code on the Game tab again.

### Another computer can't open web control

See [When another computer can't connect](12-web-control.md#when-another-computer-cant-connect).

### The scoreboard reader reads wrong numbers

- Is each box snug around its digits, including every digit the number can have?
- Try the other **Digits** setting (seven-segment or printed), and **Detect** the lean again.
- Is the camera in focus, steady, and not washed out? Lower the camera's exposure if the digits glow into each other.
- Glare or something in the way: move the camera.
- Set a number that keeps misreading to **Buttons** on the Game tab, and click it in by hand.

### A graphic doesn't change when I change the roster

- Save the spreadsheet. Quiver reads it when it's saved, not while you type.
- Look under the team's score on the Game tab. If the roster couldn't be read, it says why in red (a renamed sheet, or no Name column, say).
- Is the graphic linked to the roster? In its editor, **Player** (or **Players**) should name the player or the team's starters, not **Type it in**.
- Numbers saves its own kind of file. Export the roster as an Excel file over the linked one, or keep it in Excel.
- A player graphic finds its player by number and name, so it keeps up when one of them changes. If you change both in the same save, pick the player again on the rundown.

### A font looks wrong on air

Graphics can only use fonts installed on the computer running Quiver. On a Mac, install the font with Font Book. On Windows, right-click the font file and choose **Install** (or install it for all users if the designer doesn't list it), and restart Quiver. Then open the scene in the designer and check the font's name.

### I changed a built-in graphic and want the original back

Open it on the Design tab, select nothing, and click **Go back to the original** at the bottom of the scene's settings.

### Something else

The log in the settings folder (`quiver.log`; open the folder with **Settings → This Mac → Show settings folder**, or **This PC** on Windows) says what Quiver did and what went wrong. It helps when reporting a problem.

Back to [the guide](README.md).
