# Overlay Studio on Windows

Overlay Studio also runs on 64-bit Windows 11, and on Windows 10 from version 1903 (it's been tested on Windows 11). Everything in this guide works the same there: the show, the designer, the game, all four kinds of output and the scoreboard reader. This page covers what's different.

The Windows version is new: releases carry its installer from the first one published after it, and from then on it updates itself the way the Mac version does.

## What you need

- A 64-bit PC with Windows 11, or Windows 10 version 1903 or later.
- Microsoft Edge WebView2, which draws the window and the graphics. It comes with Windows 11 and with Microsoft Edge; if Overlay Studio doesn't open at all, install the *Evergreen Runtime* from [Microsoft](https://developer.microsoft.com/microsoft-edge/webview2/).
- For NDI: the free [NDI Tools](https://ndi.video/tools/), as on the Mac. Restart Overlay Studio after installing them.

## Install

1. Run **Overlay Studio_<version>_x64-setup.exe**. Windows may say it protected your PC, because the installer isn't signed: click **More info**, then **Run anyway**.
2. Click through the installer. It installs just for you (no administrator password), into `%LOCALAPPDATA%\Overlay Studio`, and adds Overlay Studio to the Start menu (and to the desktop, if you tick that at the end). If the PC is missing WebView2, the installer downloads it.
3. The first time an output or the phone page starts, Windows Defender Firewall asks whether Overlay Studio may use the network. Allow it on **private networks**, or phones, SRT receivers and RTMP players on other computers can't reach it.

Overlay Studio keeps itself up to date: when there's a new version, a bar at the top of the window offers **Install and restart**. It downloads the new installer, checks that it's genuine, closes the app, installs with a progress bar and reopens it, with everything you've set up. (You can also run a newer installer yourself.) To uninstall, use **Settings → Apps → Installed apps → Overlay Studio → Uninstall**. Your settings, scenes and pictures stay for next time unless you tick **Delete the application data**.

Test builds can also come as a zip with **Overlay Studio.exe** and **WebView2Loader.dll**, which run from any folder without installing. Keep the two files together.

## What's different

- **Settings folder**: `%APPDATA%\Overlay Studio` (paste that into File Explorer's address bar, or use **Settings → Show settings folder**). Copy it to another PC to move everything, as on the Mac.
- **Opening at sign-in**: **Settings → This PC → Open Overlay Studio when you sign in**.
- **Display outputs**: each display is listed by the name Windows gives it, and stays the same output when you restart, as long as it's plugged into the same port.
- **Cameras and capture cards**: if none show up, or the reader says Windows isn't letting Overlay Studio use cameras, open **Settings → Privacy & security → Camera** and turn on **Let desktop apps access your camera**.
- **Video files** for the reader: MP4, MOV, M4V, WMV, AVI and MKV, if Windows can play them. HEVC (H.265) video needs Microsoft's *HEVC Video Extensions* from the Microsoft Store.
- **Printed or matrix digits** are read with Windows' own text recognition, which needs a language with text recognition installed. English versions of Windows have one.
- **Fonts**: graphics can use any font installed on the PC. To install one, right-click the font file and choose **Install** (or use **Settings → Personalization → Fonts**).
- **Keyboard**: where the guide says **⌘**, use **Ctrl**.
