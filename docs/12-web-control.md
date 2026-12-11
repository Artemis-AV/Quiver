# Web control

Web control lets other computers on your network run Quiver in a web browser. They get Quiver's whole window, with the Show, Design, Game, Outputs, Scoreboard reader and Settings tabs, and everything they do happens on the computer running Quiver. The graphics still go out from that computer, over NDI, SRT, RTMP or HDMI, so the other computers don't need Quiver installed.

A laptop at the scorer's table can keep score while another runs the lower thirds, a producer can build the rundown from the press box, or you can run the whole show from a computer that's easier to reach than the one wired into the switcher.

Web control is off until you turn it on. Whoever opens it can do everything in Quiver, so it takes a link or an access code of its own, and it only works on your network.

![Web control in Settings: the link, the access code and the computers using it](images/web-control.png)

## Turning it on

1. On the computer running Quiver, open the **Settings** tab.
2. Under **Web control**, turn on **Let other computers on this network run Quiver in a web browser**.
3. Quiver shows a **Link**, an **Access code**, and a code to scan with a tablet.

If the Mac asks whether Quiver may accept incoming network connections, choose **Allow**. On Windows, Windows Defender Firewall may ask the same thing; allow Quiver on private networks.

Web control uses the same port as [phone control](09-settings-and-troubleshooting.md#the-settings-tab) (18120, unless you changed it). It works whether phone control is on or off.

## Opening it on another computer

Any up-to-date browser works, including Safari, Chrome, Edge and Firefox, on a Mac, a Windows PC, a Chromebook or an iPad.

- **With the link**: choose **Copy** and get the link to the other computer (in a message, or an email to yourself), or scan the code with a tablet's camera. Opening the link signs that browser in.
- **With the access code**: on the other computer, go to the address shown next to the code, like `http://192.168.1.20:18120/app`, and type the code. Spaces and capital letters don't matter.

![Signing in on another computer with the access code](images/web-sign-in.png)

The browser stays signed in, so next time, just go to the address again. In Settings on the computer running Quiver, **Using it now** lists the computers using web control, and Quiver tells you when a new one starts.

## What's different in a browser

Almost nothing: every tab and button works the same, and the window's [keyboard shortcuts](03-running-the-show.md#take-ids-and-the-keyboard) work too (with Ctrl in place of ⌘ on a Windows PC). These are the differences:

- **Files come from the computer you're on.** Choosing a team's logo, a picture for a graphic, a roster spreadsheet, a scene to import or a video for the [scoreboard reader](05-scoreboard-reader.md) opens the browser's own file dialog, and sends the file to the computer running Quiver. **Export…** in the designer downloads the scene, and clicking a linked roster's name downloads the spreadsheet.
- **A roster sent from a browser is a copy.** Quiver keeps the copy it was sent, so editing the spreadsheet on your computer afterwards doesn't change the graphics. When you've changed it, link it again to send the new version.
- **Fonts**: the designer lists the fonts installed on the computer running Quiver, and that's what the outputs use. The previews in your browser show a font only if it's installed on your computer too. The fonts that come with Quiver always show.
- **Previews** are live, as they are in the app. On slow Wi-Fi they can stutter, but the outputs aren't affected.
- **Some things stay on the computer running Quiver**: turning web control on and off and its link, the port, opening Quiver at login, the settings folder, and installing updates.

Several people can use Quiver at once, from its window and from browsers, and each sees the others' changes within a moment. When two people change the same thing at the same moment, the last change wins.

Closing the browser, or the computer it's on going to sleep, changes nothing on the computer running Quiver. The outputs keep going, and so does whatever's on air. If that computer can't be reached, the browser says so and keeps trying.

## Keeping it safe

Anyone with the link or the access code can do everything in Quiver, including changing the outputs and taking graphics on and off air.

- Share them only with people you trust, and use web control only on a network you trust (your own, or one just for your gear). Web control isn't encrypted, so don't open it to the internet.
- **New link** makes a new link and access code. Every browser using the old ones is signed out at once.
- Turning web control off locks every browser out until it's turned back on.
- The [phone link](02-game-day.md#keeping-score-from-a-phone) can't open web control. It only reaches the phone page and its commands.

To sign a browser out, choose **Sign out** under **Web control** on its Settings tab.

## When another computer can't connect

- Both computers must be on the same network. Guest Wi-Fi and many school networks keep devices from reaching each other; a small travel router for your gear avoids that.
- Is **Settings → Web control** on, on the computer running Quiver?
- Allow Quiver through the firewall. On a Mac, that's in **System Settings → Network → Firewall → Options**. On Windows, it's in **Windows Security → Firewall & network protection → Allow an app through firewall**.
- The address changes when the computer running Quiver joins another network. Check the link in its Settings.
- If the browser asks for the access code again, someone made a **New link**. Get the new link or code from the computer running Quiver.
