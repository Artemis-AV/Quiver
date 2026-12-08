# Getting started

Quiver makes the graphics for a live sports broadcast (the scorebug, names, scores, sponsors) and sends them to whatever puts your show together: vMix, OBS, a TriCaster, an ATEM switcher, or a stream encoder.

It works in three parts:

1. **The game.** On the **Game** tab you set up the two teams and keep score. (Or point a camera at the gym's scoreboard and let the app read it: see [The scoreboard reader](05-scoreboard-reader.md).)
2. **The show.** On the **Show** tab you put graphics on air and take them off: the scorebug, lower thirds, full screens and more. Every graphic fills in the teams, score and clock by itself.
3. **The outputs.** On the **Outputs** tab you choose where the graphics go. Your video software or switcher lays them over the camera picture.

You can also design your own graphics on the **Design** tab, or change the ones that come with the app.

## What you need

- A Mac with Apple Silicon (an M1 chip or newer) running macOS 13 or later. (Or a Windows PC: see [Quiver on Windows](10-windows.md).)
- For NDI (the easiest way into vMix, OBS or a TriCaster): the free [NDI Tools](https://ndi.video/tools/), which include the NDI runtime. Quiver finds it by itself.
- For an ATEM or another switcher: a way to connect the Mac's HDMI (or USB-C) display output to the switcher's input.

## Install

1. Download Quiver for Mac from [artemis-av.com/download](https://artemis-av.com/download/). It's a zip file (`Quiver-<version>-mac-arm64.zip`): double-click it to unzip it.
2. Drag **Quiver** into your **Applications** folder.
3. Open it. The first time, macOS blocks it because it isn't notarized by Apple. Open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway** next to the message about Quiver. You only do this once.

After that, the app keeps itself up to date (see [Settings and troubleshooting](09-settings-and-troubleshooting.md#updates)).

## The window

Along the top are six tabs:

| Tab | What it's for |
| --- | --- |
| **Show** | Running the graphics: the rundown, the buttons, Take, and the Preview and Program monitors. |
| **Design** | Designing graphics (templates), or changing the ones that come with the app. |
| **Game** | The sport, the teams, the score and the clock, and the scorebug's look and position. |
| **Outputs** | Where the graphics go: NDI, SRT, RTMP or a display. |
| **Scoreboard reader** | Reading the score off the gym's scoreboard with a camera. |
| **Settings** | Phone control, NDI, the RTMP server, updates. |

At the top right, two lights show at a glance:

- **Scorebug on air** (red light) or **Scorebug off air**.
- **0 watching**: how many receivers (vMix, OBS, a player) are taking the outputs right now. The light turns green when someone's watching, and amber when an output has a problem (go to the Outputs tab to see what's wrong).

When an update is ready, a bar across the top of the window offers it.

![The Show tab](images/show-tab.png)

## Your first game in ten minutes

### 1. Send the graphics out

1. Click the **Outputs** tab, then **+ New output**.
2. Click the name at the top of the card ("Feed 1") and type a name, like *Graphics*.
3. Leave the picture at **1920 × 1080** and pick the frame rate your show runs at (most US shows run at **29.97** or **59.94**).
4. Leave **NDI** on, and click **Add output**.

In vMix, add an input, choose **NDI**, and pick the source with your Mac's name and *Graphics* in it. In OBS, add an **NDI Source** (with the DistroAV plugin). Put it above your camera, and the see-through parts of the graphics show your camera underneath.

Using an ATEM or another switcher with HDMI instead? See [Outputs](04-outputs.md#display-hdmi-into-a-switcher).

### 2. Set up the teams

1. Click the **Game** tab.
2. Under **Sport**, pick yours: **Basketball**, **Football**, **Baseball** or **Softball**.
3. Type each team's name in the box at the top of its card (home on the left, away on the right).
4. Click the colored square next to the name to pick the team's color.
5. Click the **+** square to the left of the name to pick the team's logo (a PNG with a see-through background looks best).

### 3. Put the scorebug on air

Click **Put the scorebug on air** on the Game tab. The scorebug wipes in on every output, and the button turns red: **ON AIR — click to take it off**. (The **Scorebug** button on the Show tab does the same thing.)

### 4. Keep score

Use the big **+1**, **+2** and **+3** buttons (in football, **+6**, **+3**, **+2**, **+1**) and **Start clock**. The scorebug changes on air as you click. [Game day](02-game-day.md) explains every button for each sport.

### 5. Put up a name

1. Click the **Show** tab.
2. Next to **Rundown**, click **+ Add**.
3. Under **Lower thirds**, click **Name and title**.
4. Type a name and a title, like *Dana Price* and *Head Coach*. The picture on the left shows how it will look.
5. Click **Add and take**. The lower third goes on air.

To take it off, click **Clear** on its row in the rundown, or press the **−** (minus) key.

### 6. Closing and quitting

Closing the window doesn't stop anything: the outputs keep running, and Quiver stays in the Dock. Click its Dock icon to open the window again. **⌘Q** (or **Quiver → Quit**) quits the app and stops the outputs. (On Windows, closing the window quits: see [Quiver on Windows](10-windows.md#whats-different-on-windows).)

## Where everything is saved

Everything saves as you go: the teams and score, the rundown and buttons, the outputs, and your own designs. Graphics that were on air when you quit are back on air when you open the app again.

It's all kept in a folder on your Mac: `~/Library/Application Support/Quiver`. **Settings → Show settings folder** opens it in Finder. Your own designs are in its `templates` folder, and the pictures you've added (logos, sponsors) are in its `media` folder.

Next: [Game day](02-game-day.md).
